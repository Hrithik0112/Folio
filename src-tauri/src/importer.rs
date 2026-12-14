use std::{
    collections::{HashSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use uuid::Uuid;
use walkdir::WalkDir;
use zip::ZipArchive;

use crate::{
    db::Vault,
    document::{
        is_markdown, local_reference, read_document, safe_file, ASSET_LIMIT, MARKDOWN_LIMIT,
    },
    error::Error,
    library::{duplicate, index_file, Previous, BUNDLE_MARKER},
};

const MIB: u64 = 1024 * 1024;
const ZIP_LIMIT: u64 = 512 * MIB;
const TOTAL_LIMIT: u64 = 2048 * MIB;
const ENTRY_LIMIT: usize = 10_000;
const INPUT_LIMIT: usize = 64;
const RESULTS_LIMIT: usize = 60;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DuplicatePolicy {
    Skip,
    Keep,
    Update,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum ImportStatus {
    Running,
    Completed,
    Cancelled,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Imported,
    Skipped,
    Failed,
}

#[derive(Clone, Serialize)]
struct Item {
    name: String,
    outcome: Outcome,
    detail: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    id: String,
    pub vault_id: String,
    status: ImportStatus,
    queued: usize,
    importing: Option<String>,
    completed: usize,
    skipped: usize,
    failed: usize,
    retryable: usize,
    items: VecDeque<Item>,
}

#[derive(Clone)]
struct Input {
    path: PathBuf,
    document: Option<PathBuf>,
}

struct Run {
    report: Mutex<Report>,
    retry: Mutex<Vec<Input>>,
    cancelled: AtomicBool,
    policy: DuplicatePolicy,
}

#[derive(Default)]
pub struct Imports(Mutex<Option<Arc<Run>>>);

impl Imports {
    pub fn running(&self) -> bool {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|run| run.report.lock().unwrap().status == ImportStatus::Running)
    }

    pub fn report(&self) -> Option<Report> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .map(|run| run.report.lock().unwrap().clone())
    }

    pub fn cancel(&self, id: &str) {
        if let Some(run) = self.0.lock().unwrap().as_ref() {
            if run.report.lock().unwrap().id == id {
                run.cancelled.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn start(
        &self,
        paths: Vec<PathBuf>,
        policy: DuplicatePolicy,
        vault: Vault,
        db: Connection,
        lock: File,
    ) -> Result<Report, Error> {
        let inputs = paths
            .into_iter()
            .map(|path| Input {
                path,
                document: None,
            })
            .collect();
        self.start_inputs(inputs, policy, vault, db, lock)
    }

    pub fn retry(
        &self,
        id: &str,
        vault: Vault,
        db: Connection,
        lock: File,
    ) -> Result<Report, Error> {
        let (inputs, policy) = {
            let current = self.0.lock().unwrap();
            let run = current.as_ref().ok_or(Error::NoImport)?;
            let report = run.report.lock().unwrap();
            if report.id != id || report.vault_id != vault.id {
                return Err(Error::NoImport);
            }
            if report.status == ImportStatus::Running {
                return Err(Error::ImportBusy);
            }
            let inputs = run.retry.lock().unwrap().clone();
            (inputs, run.policy)
        };
        self.start_inputs(inputs, policy, vault, db, lock)
    }

    fn start_inputs(
        &self,
        inputs: Vec<Input>,
        policy: DuplicatePolicy,
        vault: Vault,
        mut db: Connection,
        lock: File,
    ) -> Result<Report, Error> {
        let mut current = self.0.lock().unwrap();
        if current
            .as_ref()
            .is_some_and(|run| run.report.lock().unwrap().status == ImportStatus::Running)
        {
            return Err(Error::ImportBusy);
        }
        if inputs.is_empty() {
            return Err(Error::NoImport);
        }
        if inputs
            .iter()
            .filter(|input| input.document.is_none())
            .count()
            > INPUT_LIMIT
        {
            return Err(Error::TooManyInputs);
        }
        let mut distinct = HashSet::new();
        let inputs: Vec<_> = inputs
            .into_iter()
            .filter(|input| distinct.insert((input.path.clone(), input.document.clone())))
            .collect();
        let report = Report {
            id: Uuid::new_v4().to_string(),
            vault_id: vault.id,
            status: ImportStatus::Running,
            queued: inputs.len(),
            importing: None,
            completed: 0,
            failed: 0,
            skipped: 0,
            retryable: 0,
            items: VecDeque::new(),
        };
        let run = Arc::new(Run {
            report: Mutex::new(report.clone()),
            retry: Mutex::new(Vec::new()),
            cancelled: AtomicBool::new(false),
            policy,
        });
        *current = Some(run.clone());
        std::thread::spawn(move || {
            let result = lock
                .lock()
                .map_err(ImportError::from)
                .and_then(|()| recover(&mut db, &vault.path).map_err(ImportError::from))
                .and_then(|()| import_directory(&vault.path));
            match result {
                Ok(library) => {
                    let batches = group_inputs(inputs);
                    for (input, documents) in batches {
                        if run.cancelled() {
                            break;
                        }
                        run.import_input(&mut db, &vault.path, &library, input, documents);
                    }
                }
                Err(error) => {
                    if !run.cancelled() {
                        for input in inputs {
                            run.record(&input, Err(error.clone_for_report()));
                        }
                    }
                }
            }
            let mut report = run.report.lock().unwrap();
            report.status = if run.cancelled() {
                ImportStatus::Cancelled
            } else {
                ImportStatus::Completed
            };
            report.queued = 0;
            report.importing = None;
        });
        Ok(report)
    }
}

#[derive(Debug, thiserror::Error)]
enum ImportError {
    #[error("This library is not writable. Choose a writable library to import.")]
    Unwritable,
    #[error("This input must be a Markdown file, ZIP archive, or folder.")]
    Unsupported,
    #[error("The ZIP contains an unsafe or unsupported entry.")]
    UnsafeArchive,
    #[error("The ZIP could not be read or is damaged.")]
    DamagedArchive,
    #[error("This input exceeds the import size or entry limit.")]
    Limit,
    #[error("No Markdown documents were found.")]
    NoDocuments,
    #[error("Folio can update imported bundles. Choose Keep both to preserve this source file.")]
    UnmanagedUpdate,
    #[error("This folder contains the active library. Choose a smaller input folder.")]
    VaultAncestor,
    #[error("Import cancelled.")]
    Cancelled,
    #[error("Bundle saved. Rescan the folder to finish indexing this article.")]
    PendingIndex,
    #[error("{0}")]
    Detail(String),
    #[error("A file could not be read or written.")]
    Io(#[from] io::Error),
    #[error("Folio could not record this imported document.")]
    Storage(#[from] Error),
    #[error("Folio could not record this imported document.")]
    Database(#[from] rusqlite::Error),
}

impl ImportError {
    fn clone_for_report(&self) -> Self {
        Self::Detail(self.to_string())
    }
}

impl Run {
    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn import_input(
        &self,
        db: &mut Connection,
        root: &Path,
        library: &Path,
        input: Input,
        wanted: Vec<PathBuf>,
    ) {
        {
            let mut report = self.report.lock().unwrap();
            report.importing = Some(label(&input.path));
        }
        let result = Source::open(db, root, library, &input.path, &|| self.cancelled());
        let source = match result {
            Ok(source) => source,
            Err(ImportError::Cancelled) => return,
            Err(error) => {
                if wanted.is_empty() {
                    self.record(&input, Err(error));
                } else {
                    for document in wanted {
                        self.record(
                            &Input {
                                path: input.path.clone(),
                                document: Some(document),
                            },
                            Err(error.clone_for_report()),
                        );
                    }
                }
                return;
            }
        };
        let documents = if wanted.is_empty() {
            self.report.lock().unwrap().queued += source.documents.len().saturating_sub(1);
            source.documents.clone()
        } else {
            wanted
        };
        let mut remaining = TOTAL_LIMIT;
        for relative in documents {
            if self.cancelled() {
                break;
            }
            let document = Input {
                path: input.path.clone(),
                document: Some(relative.clone()),
            };
            self.report.lock().unwrap().importing = Some(label(&relative));
            let result = import_document(self, db, root, &source.root, &relative, &mut remaining);
            self.record(&document, result);
        }
        if let Some(stage) = source.stage {
            stage.close(db);
        }
    }

    fn record(&self, input: &Input, result: Result<(Outcome, String), ImportError>) {
        if matches!(result, Err(ImportError::Cancelled)) {
            return;
        }
        let (outcome, detail, retryable) = match result {
            Ok((outcome, detail)) => (outcome, detail, false),
            Err(error) => {
                let retryable = !matches!(error, ImportError::PendingIndex);
                if retryable {
                    self.retry.lock().unwrap().push(input.clone());
                }
                (Outcome::Failed, error.to_string(), retryable)
            }
        };
        let mut report = self.report.lock().unwrap();
        report.queued = report.queued.saturating_sub(1);
        report.retryable += usize::from(retryable);
        match outcome {
            Outcome::Imported => report.completed += 1,
            Outcome::Skipped => report.skipped += 1,
            Outcome::Failed => report.failed += 1,
        }
        if report.items.len() == RESULTS_LIMIT {
            // Retain actionable failures in preference to routine successes.
            let position = report
                .items
                .iter()
                .position(|item| item.outcome != Outcome::Failed);
            if let Some(position) = position {
                report.items.remove(position);
            } else if outcome == Outcome::Failed {
                report.items.pop_front();
            } else {
                return;
            }
        }
        report.items.push_back(Item {
            name: label(input.document.as_deref().unwrap_or(&input.path)),
            outcome,
            detail,
        });
    }
}

fn group_inputs(inputs: Vec<Input>) -> Vec<(Input, Vec<PathBuf>)> {
    let mut groups: Vec<(Input, Vec<PathBuf>)> = Vec::new();
    for mut input in inputs {
        let document = input.document.take();
        if let Some(document) = document {
            if let Some((_, documents)) = groups
                .iter_mut()
                .find(|(group, documents)| group.path == input.path && !documents.is_empty())
            {
                documents.push(document);
            } else {
                groups.push((input, vec![document]));
            }
        } else if !groups.iter().any(|(group, _)| group.path == input.path) {
            groups.push((input, Vec::new()));
        }
    }
    groups
}

fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .chars()
        .take(200)
        .collect()
}

fn import_directory(root: &Path) -> Result<PathBuf, ImportError> {
    let path = root.join("Library");
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(_) => return Err(ImportError::Unwritable),
    }
    if !fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
        return Err(ImportError::Unwritable);
    }
    Ok(path)
}

struct Stage {
    dir: TempDir,
    relative: String,
}

impl Stage {
    fn open(db: &Connection, library: &Path) -> Result<Self, ImportError> {
        let dir = tempfile::Builder::new()
            .prefix(".folio-stage-")
            .tempdir_in(library)
            .map_err(|error| {
                if matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                ) {
                    ImportError::Unwritable
                } else {
                    error.into()
                }
            })?;
        let relative = format!("Library/{}", label(dir.path()));
        db.execute("INSERT INTO import_stages (path) VALUES (?1)", [&relative])?;
        Ok(Self { dir, relative })
    }

    fn close(self, db: &Connection) {
        if self.dir.close().is_ok() {
            let _ = db.execute(
                "DELETE FROM import_stages WHERE path = ?1",
                [&self.relative],
            );
        }
    }
}

pub fn recover(db: &mut Connection, root: &Path) -> Result<(), Error> {
    if !fs::symlink_metadata(root.join("Library")).is_ok_and(|metadata| metadata.is_dir()) {
        return Ok(());
    }
    let stages = {
        let mut q = db.prepare("SELECT path FROM import_stages")?;
        let rows = q.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for stage in stages {
        if stage
            .strip_prefix("Library/.folio-stage-")
            .is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
            })
        {
            match fs::remove_dir_all(root.join(&stage)) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => continue,
            }
        }
        db.execute("DELETE FROM import_stages WHERE path = ?1", [&stage])?;
    }
    let pending = {
        let mut q =
            db.prepare("SELECT path, document, replace_row, replace_bundle FROM pending_bundles")?;
        let rows = q.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (bundle, document, replaces, previous_bundle) in pending {
        if bundle
            .strip_prefix("Library/")
            .is_some_and(|name| Uuid::parse_str(name).is_ok())
        {
            let bundle = Path::new(&bundle);
            let path = bundle.join(document);
            if safe_file(root, &path).is_some() {
                index_file(
                    db,
                    root,
                    &path,
                    Some(bundle),
                    replaces.map(|row_id| Previous {
                        row_id,
                        bundle: previous_bundle,
                    }),
                )?;
                continue;
            }
        }
        db.execute("DELETE FROM pending_bundles WHERE path = ?1", [&bundle])?;
    }
    Ok(())
}

struct Source {
    root: PathBuf,
    documents: Vec<PathBuf>,
    stage: Option<Stage>,
}

impl Source {
    fn open(
        db: &Connection,
        vault: &Path,
        library: &Path,
        input: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, ImportError> {
        let info = input.symlink_metadata()?;
        if info.is_symlink() {
            return Err(ImportError::Unsupported);
        }
        let input = input.canonicalize()?;
        if info.is_file() && is_markdown(&input) {
            return Ok(Self {
                root: input.parent().ok_or(ImportError::Unsupported)?.to_owned(),
                documents: vec![input.file_name().ok_or(ImportError::Unsupported)?.into()],
                stage: None,
            });
        }
        let (root, stage) = if info.is_dir() {
            if vault.starts_with(&input) {
                return Err(ImportError::VaultAncestor);
            }
            (input, None)
        } else if info.is_file()
            && input
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("zip"))
        {
            let stage = Stage::open(db, library)?;
            if let Err(error) = extract(&input, stage.dir.path(), cancelled) {
                stage.close(db);
                return Err(error);
            }
            (stage.dir.path().canonicalize()?, Some(stage))
        } else {
            return Err(ImportError::Unsupported);
        };
        let documents = discover_documents(&root, cancelled);
        match documents {
            Ok(documents) => Ok(Self {
                root,
                documents,
                stage,
            }),
            Err(error) => {
                if let Some(stage) = stage {
                    stage.close(db);
                }
                Err(error)
            }
        }
    }
}

fn discover_documents(
    root: &Path,
    cancelled: &impl Fn() -> bool,
) -> Result<Vec<PathBuf>, ImportError> {
    let mut documents = Vec::new();
    let entries = WalkDir::new(root)
        .follow_links(false)
        .max_open(32)
        .into_iter()
        .filter_entry(|entry| {
            entry.depth() == 0
                || (!entry.file_name().to_string_lossy().starts_with('.')
                    && entry.file_name() != "__MACOSX")
        });
    for (index, entry) in entries.enumerate() {
        if cancelled() {
            return Err(ImportError::Cancelled);
        }
        if index > ENTRY_LIMIT {
            return Err(ImportError::Limit);
        }
        let entry =
            entry.map_err(|_| ImportError::Detail("A folder entry could not be read.".into()))?;
        if entry.file_type().is_file() && is_markdown(entry.path()) {
            documents.push(
                entry
                    .path()
                    .strip_prefix(root)
                    .expect("row from root")
                    .to_owned(),
            );
        }
    }
    if documents.is_empty() {
        return Err(ImportError::NoDocuments);
    }
    documents.sort_unstable();
    Ok(documents)
}

fn extract(
    zip: &Path,
    destination: &Path,
    cancelled: &impl Fn() -> bool,
) -> Result<(), ImportError> {
    let mut file = File::open(zip)?;
    let (expected_count, directory_start) = zip_directory(&mut file)?;
    let mut archive = ZipArchive::new(file).map_err(|_| ImportError::DamagedArchive)?;
    if archive.len() != expected_count
        || archive.central_directory_start() != directory_start
        || archive.offset() != 0
    {
        return Err(ImportError::UnsafeArchive);
    }
    let mut remaining = TOTAL_LIMIT;
    let mut seen = HashSet::new();
    for index in 0..archive.len() {
        if cancelled() {
            return Err(ImportError::Cancelled);
        }
        let mut entry = archive
            .by_index(index)
            .map_err(|_| ImportError::DamagedArchive)?;
        let name = entry.name();
        if name.len() > 4096 || name.contains(['\\', ':']) || name.chars().any(char::is_control) {
            return Err(ImportError::UnsafeArchive);
        }
        let relative = entry.enclosed_name().ok_or(ImportError::UnsafeArchive)?;
        if relative.as_os_str().is_empty()
            || relative.components().count() > 64
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            || name.split('/').any(|part| part == "." || part == "..")
            || !seen.insert(relative.clone())
            || entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|mode| !matches!(mode & 0o170000, 0 | 0o100000 | 0o040000))
        {
            return Err(ImportError::UnsafeArchive);
        }
        let path = destination.join(&relative);
        if entry.is_dir() {
            if entry.size() != 0 {
                return Err(ImportError::UnsafeArchive);
            }
            fs::create_dir_all(path)?;
        } else if entry.is_file() {
            let cap = file_limit(&path);
            if entry.size() > cap.min(remaining) {
                return Err(ImportError::Limit);
            }
            fs::create_dir_all(path.parent().ok_or(ImportError::UnsafeArchive)?)?;
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)?;
            copy_bounded(&mut entry, &mut output, cap, &mut remaining, cancelled)?;
        } else {
            return Err(ImportError::UnsafeArchive);
        }
    }
    Ok(())
}

// Check the entry count before the ZIP reader allocates its central directory.
fn zip_directory(file: &mut File) -> Result<(usize, u64), ImportError> {
    const END_RECORD_SIZE: usize = 22;
    let length = file.metadata()?.len();
    if length > ZIP_LIMIT {
        return Err(ImportError::Limit);
    }
    let tail_length = length.min((END_RECORD_SIZE + u16::MAX as usize) as u64);
    let start = length - tail_length;
    let mut tail = vec![0; tail_length as usize];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut tail)?;
    let read_u16 = |bytes: &[u8], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let read_u32 =
        |bytes: &[u8], at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let (offset, end) = tail
        .windows(END_RECORD_SIZE)
        .enumerate()
        .rev()
        .find(|(offset, record)| {
            record.starts_with(b"PK\x05\x06")
                && offset + END_RECORD_SIZE + usize::from(read_u16(record, 20)) == tail.len()
        })
        .ok_or(ImportError::DamagedArchive)?;
    let count = usize::from(read_u16(end, 10));
    let directory = u64::from(read_u32(end, 16));
    let directory_size = u64::from(read_u32(end, 12));
    if count > ENTRY_LIMIT || directory_size > 64 * MIB {
        return Err(ImportError::Limit);
    }
    if read_u16(end, 4) != 0
        || read_u16(end, 6) != 0
        || usize::from(read_u16(end, 8)) != count
        || directory + directory_size != start + offset as u64
    {
        return Err(ImportError::UnsafeArchive);
    }
    Ok((count, directory))
}

fn file_limit(path: &Path) -> u64 {
    if is_markdown(path) {
        MARKDOWN_LIMIT
    } else {
        ASSET_LIMIT
    }
}

fn copy_bounded(
    input: &mut impl Read,
    output: &mut impl Write,
    limit: u64,
    remaining: &mut u64,
    cancelled: &impl Fn() -> bool,
) -> Result<(), ImportError> {
    let mut copied = 0;
    let mut buffer = [0; 64 * 1024];
    loop {
        if cancelled() {
            return Err(ImportError::Cancelled);
        }
        let bytes = input.read(&mut buffer)?;
        if bytes == 0 {
            return Ok(());
        }
        copied += bytes as u64;
        if copied > limit || bytes as u64 > *remaining {
            return Err(ImportError::Limit);
        }
        *remaining -= bytes as u64;
        output.write_all(&buffer[..bytes])?;
    }
}

fn import_document(
    run: &Run,
    db: &mut Connection,
    vault: &Path,
    source: &Path,
    relative: &Path,
    remaining: &mut u64,
) -> Result<(Outcome, String), ImportError> {
    let stage = Stage::open(db, &vault.join("Library"))?;
    let result = publish(run, db, vault, &stage, source, relative, remaining);
    stage.close(db);
    result
}

fn publish(
    run: &Run,
    db: &mut Connection,
    vault: &Path,
    stage: &Stage,
    source: &Path,
    relative: &Path,
    remaining: &mut u64,
) -> Result<(Outcome, String), ImportError> {
    let contents = stage.dir.path().join("bundle");
    fs::create_dir(&contents)?;
    let cancelled = || run.cancelled();
    if !copy_path(source, &contents, relative, remaining, &cancelled)? {
        return Err(ImportError::Unsupported);
    }
    let document = read_document(&contents.join(relative)).map_err(|e| {
        if e.kind() == io::ErrorKind::Other {
            ImportError::Detail(e.to_string())
        } else {
            e.into()
        }
    })?;
    if document.too_many_references {
        return Err(ImportError::Limit);
    }
    let replacing = match (run.policy, duplicate(db, &document)?) {
        (DuplicatePolicy::Skip, Some(_)) => {
            return Ok((Outcome::Skipped, "Already in this library.".into()))
        }
        (DuplicatePolicy::Update, Some(previous)) => {
            if previous.bundle.is_none() {
                return Err(ImportError::UnmanagedUpdate);
            }
            Some(previous)
        }
        _ => None,
    };
    let mut paths = HashSet::from([relative.to_owned()]);
    let mut missing = 0;
    for (reference, is_image) in &document.references {
        if reference.starts_with('#') {
            continue;
        }
        if let Ok(url) = url::Url::parse(reference) {
            if *is_image || !matches!(url.scheme(), "http" | "https" | "mailto") {
                missing += 1;
            }
        } else if let Some(path) = local_reference(relative, reference) {
            if paths.insert(path.clone())
                && !copy_path(source, &contents, &path, remaining, &cancelled)?
            {
                missing += 1;
            }
        } else {
            missing += 1;
        }
    }
    let document_path = relative.to_str().ok_or(ImportError::Unsupported)?;
    fs::write(contents.join(BUNDLE_MARKER), document_path)?;
    if run.cancelled() {
        return Err(ImportError::Cancelled);
    }
    let bundle = format!("Library/{}", Uuid::new_v4());
    db.execute("INSERT INTO pending_bundles (path, document, replace_row, replace_bundle) VALUES (?1, ?2, ?3, ?4)",
        params![bundle, document_path, replacing.as_ref().map(|p| p.row_id), replacing.as_ref().and_then(|p| p.bundle.as_deref())])?;
    if let Err(error) = fs::rename(&contents, vault.join(&bundle)) {
        db.execute("DELETE FROM pending_bundles WHERE path = ?1", [&bundle])?;
        return Err(error.into());
    }
    let path = Path::new(&bundle);
    let updated = replacing.is_some();
    index_file(db, vault, &path.join(relative), Some(path), replacing)
        .map_err(|_| ImportError::PendingIndex)?;
    let action = if updated {
        "Updated; the previous bundle remains on disk."
    } else {
        "Imported."
    };
    let detail = if missing == 0 {
        action.into()
    } else {
        format!("{action} {missing} references could not be copied.")
    };
    Ok((Outcome::Imported, detail))
}

fn copy_path(
    source: &Path,
    destination: &Path,
    path: &Path,
    remaining: &mut u64,
    cancelled: &impl Fn() -> bool,
) -> Result<bool, ImportError> {
    let Some(file) = safe_file(source, path) else {
        return Ok(false);
    };
    let target = destination.join(path);
    fs::create_dir_all(target.parent().ok_or(ImportError::Unsupported)?)?;
    let mut output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(target)?;
    copy_bounded(
        &mut File::open(file)?,
        &mut output,
        file_limit(path),
        remaining,
        cancelled,
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Repository,
        library::{library_page, reconcile, LibraryFilter, Sort, View},
    };
    use std::time::{Duration, Instant};
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn write_zip(path: &Path, documents: &[(&str, &[u8])]) {
        let mut archive = ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in documents {
            archive
                .start_file(
                    *name,
                    SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .unwrap();
            archive.write_all(bytes).unwrap();
        }
        archive.finish().unwrap();
    }

    fn wait(imports: &Imports) -> Report {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let report = imports.report().unwrap();
            if report.status != ImportStatus::Running {
                return report;
            }
            assert!(Instant::now() < deadline, "import did not complete");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn imports_archives_with_assets_and_applies_duplicate_policies() {
        let data = tempfile::tempdir().unwrap();
        let folders = tempfile::tempdir().unwrap();
        let root = folders.path().join("Vault");
        fs::create_dir(&root).unwrap();
        let first = folders.path().join("first.zip");
        let update = folders.path().join("update.zip");
        let bad = folders.path().join("broken.zip");
        let original = b"# Article\n\nAuthor: @reader\\_one\n\nSource: https://x.com/reader/status/1234567890123456789\n\n![Diagram](./images/test%20diagram.png)";
        write_zip(
            &first,
            &[
                ("article/article.md", original),
                (
                    "article/images/test diagram.png",
                    include_bytes!("../icons/icon.png"),
                ),
                ("post/post.md", b"# Regular post\n\nA short note."),
            ],
        );
        write_zip(&update, &[("article.md", b"# Updated article\n\nSource: https://twitter.com/reader/article/1234567890123456789")]);
        fs::write(&bad, b"not a ZIP").unwrap();

        let mut repository = Repository::open(data.path()).unwrap();
        let vault = repository.select(&root, false).unwrap();
        let imports = Imports::default();
        let start = |paths, policy| {
            imports
                .start(
                    paths,
                    policy,
                    vault.clone(),
                    repository.library(&vault.id).unwrap(),
                    repository.work_lock(&vault.id).unwrap(),
                )
                .unwrap();
            wait(&imports)
        };
        let result = start(vec![first.clone(), bad.clone()], DuplicatePolicy::Skip);
        assert_eq!((result.completed, result.failed), (2, 1));
        let db = repository.library(&vault.id).unwrap();
        let (id, relative, cover): (String, String, String) = db
            .query_row(
                "SELECT id, relative_path, cover_path FROM articles WHERE source_key IS NOT NULL",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(fs::read(vault.path.join(&relative)).unwrap(), original);
        assert_eq!(
            fs::read(vault.path.join(&cover)).unwrap(),
            include_bytes!("../icons/icon.png")
        );
        let thumbnail: String = db
            .query_row(
                "SELECT thumbnail FROM articles WHERE id = ?1",
                [&id],
                |row| row.get(0),
            )
            .unwrap();
        assert!(thumbnail.starts_with("data:image/jpeg;base64,"));

        write_zip(&bad, &[("fixed.md", b"# Repaired input")]);
        imports
            .retry(
                &result.id,
                vault.clone(),
                repository.library(&vault.id).unwrap(),
                repository.work_lock(&vault.id).unwrap(),
            )
            .unwrap();
        assert_eq!(wait(&imports).completed, 1);
        assert_eq!(
            start(vec![update.clone()], DuplicatePolicy::Skip).skipped,
            1
        );
        assert_eq!(
            start(vec![update.clone()], DuplicatePolicy::Update).completed,
            1
        );
        let title: String = db
            .query_row("SELECT title FROM articles WHERE id = ?1", [&id], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "Updated article");
        assert!(vault.path.join(relative).is_file());
        assert_eq!(start(vec![update], DuplicatePolicy::Keep).completed, 1);

        let mut db = repository.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let page =
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default()).unwrap();
        assert_eq!(page.counts, [4, 4, 0, 0, 0]);
        assert_eq!(page.articles.len(), 4);
        let stages: u64 = db
            .query_row("SELECT count(*) FROM import_stages", [], |row| row.get(0))
            .unwrap();
        assert_eq!(stages, 0);
    }

    #[test]
    fn recovers_a_published_bundle_and_discards_an_unpublished_stage() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(data.path()).unwrap();
        let vault = repository.select(root.path(), false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        let library = import_directory(&vault.path).unwrap();
        let stage = Stage::open(&db, &library).unwrap();
        let partial = stage.dir.keep();
        fs::write(partial.join("partial.md"), "in progress").unwrap();

        let bundle = format!("Library/{}", Uuid::new_v4());
        let directory = vault.path.join(&bundle);
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("article.md"), "# Final article").unwrap();
        fs::write(directory.join(BUNDLE_MARKER), "article.md").unwrap();
        db.execute(
            "INSERT INTO pending_bundles (path, document) VALUES (?1, 'article.md')",
            [&bundle],
        )
        .unwrap();

        recover(&mut db, &vault.path).unwrap();
        recover(&mut db, &vault.path).unwrap();
        assert!(!partial.exists());
        assert_eq!(
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default())
                .unwrap()
                .counts[0],
            1
        );
        let pending: u64 = db
            .query_row("SELECT count(*) FROM pending_bundles", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pending, 0);
    }

    #[test]
    fn enforces_streamed_limits_and_cancellation_before_writing() {
        let mut output = Vec::new();
        assert!(matches!(
            copy_bounded(&mut &b"test"[..], &mut output, 3, &mut 10, &|| false),
            Err(ImportError::Limit)
        ));
        assert!(matches!(
            copy_bounded(&mut &b"test"[..], &mut output, 10, &mut 3, &|| false),
            Err(ImportError::Limit)
        ));
        assert!(matches!(
            copy_bounded(&mut &b"test"[..], &mut output, 10, &mut 10, &|| true),
            Err(ImportError::Cancelled)
        ));
        assert!(output.is_empty());
    }

    #[test]
    #[ignore = "generate the Phase 0 ZIP corpus before running this fixture check"]
    fn checks_phase_zero_exporter_fixtures() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures/generated")
            .canonicalize()
            .unwrap();
        let storage = tempfile::tempdir().unwrap();
        let library = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(library.path(), false).unwrap();
        let imports = Imports::default();
        let paths = [
            "mixed-bulk.zip",
            "single-article.zip",
            "single-post.zip",
            "image-only-post.zip",
            "asset-paths.zip",
            "same-post-alternate-url.zip",
            "hash-original.zip",
            "hash-renamed.zip",
            "corrupt.zip",
        ]
        .into_iter()
        .map(|name| fixtures.join(name))
        .collect();
        imports
            .start(
                paths,
                DuplicatePolicy::Skip,
                vault.clone(),
                repository.library(&vault.id).unwrap(),
                repository.work_lock(&vault.id).unwrap(),
            )
            .unwrap();
        let report = wait(&imports);
        assert_eq!((report.completed, report.skipped, report.failed), (5, 5, 1));
        let db = repository.library(&vault.id).unwrap();
        let (title, cover_path): (String, String) = db
            .query_row(
                "SELECT title, cover_path FROM articles WHERE title = 'Asset paths'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(title, "Asset paths");
        assert!(vault.path.join(cover_path).ends_with("résumé diagram.png"));

        let (path, cover): (String, String) = db
            .query_row(
                "SELECT relative_path, cover_path FROM articles WHERE title = 'Network Notes - #10'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        let post = vault.path.join(path);
        let bundle = post.parent().unwrap();
        let mut archive =
            ZipArchive::new(File::open(fixtures.join("image-only-post.zip")).unwrap()).unwrap();
        for name in [
            "image-post.md",
            "images/image-001.png",
            "images/image-002.png",
        ] {
            let mut original = Vec::new();
            archive
                .by_name(name)
                .unwrap()
                .read_to_end(&mut original)
                .unwrap();
            assert_eq!(fs::read(bundle.join(name)).unwrap(), original, "{name}");
        }
        assert_eq!(vault.path.join(cover), bundle.join("images/image-001.png"));
    }

    #[test]
    #[ignore = "requires FOLIO_EXTRACTED_EXPORT to point to an extracted exporter batch"]
    fn checks_extracted_exporter_batch() {
        let sample = PathBuf::from(std::env::var_os("FOLIO_EXTRACTED_EXPORT").unwrap());
        let documents = discover_documents(&sample, &|| false).unwrap();
        let expected = documents.len();
        let storage = tempfile::tempdir().unwrap();
        let library = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(library.path(), false).unwrap();
        let imports = Imports::default();
        imports
            .start(
                vec![sample],
                DuplicatePolicy::Skip,
                vault.clone(),
                repository.library(&vault.id).unwrap(),
                repository.work_lock(&vault.id).unwrap(),
            )
            .unwrap();
        let report = wait(&imports);
        assert_eq!(
            (report.completed, report.skipped, report.failed),
            (expected, 0, 0)
        );
        let db = repository.library(&vault.id).unwrap();
        let rows: usize = db.query_row("SELECT count(*) FROM articles WHERE source_key IS NOT NULL AND thumbnail IS NOT NULL", [], |row| row.get(0)).unwrap();
        assert_eq!(rows, expected);
    }

    #[test]
    fn a_readable_vault_can_be_indexed_when_its_import_destination_is_unusable() {
        let storage = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let document = destination.path().join("note.md");
        fs::write(&document, "# Readable").unwrap();
        fs::write(destination.path().join("Library"), b"Existing user file").unwrap();
        let input = source.path().join("new.md");
        fs::write(&input, "# New").unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(destination.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let importer = Imports::default();
        importer
            .start(
                vec![input],
                DuplicatePolicy::Skip,
                vault.clone(),
                repo.library(&vault.id).unwrap(),
                repo.work_lock(&vault.id).unwrap(),
            )
            .unwrap();
        let report = wait(&importer);
        assert_eq!(report.failed, 1);
        assert!(report.items[0].detail.contains("Choose a writable library"));
        assert_eq!(fs::read_to_string(document).unwrap(), "# Readable");
        assert_eq!(
            fs::read(vault.path.join("Library")).unwrap(),
            b"Existing user file"
        );
        assert_eq!(
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default())
                .unwrap()
                .counts[0],
            1
        );
    }
}
