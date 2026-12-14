use std::{
    collections::{hash_map::DefaultHasher, HashSet},
    fs::{self, Metadata},
    hash::{Hash, Hasher},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use walkdir::WalkDir;

use crate::{
    document::{cover, cover_candidates, is_markdown, read_document, safe_file, Document},
    error::Error,
};

pub const BUNDLE_MARKER: &str = ".folio-document";

pub struct ScanProgress {
    pub files: u64,
    pub warnings: u64,
}

pub fn reconcile(
    db: &mut Connection,
    root: &Path,
    mut cancelled: impl FnMut() -> bool,
    mut progress: impl FnMut(&ScanProgress),
) -> Result<bool, Error> {
    fs::read_dir(root)?;
    let retired: HashSet<String> = {
        let mut statement = db.prepare("SELECT path FROM retired_bundles")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut seen = HashSet::new();
    let mut result = ScanProgress {
        files: 0,
        warnings: 0,
    };
    let mut unreadable_directory = false;
    let mut entries = WalkDir::new(root)
        .follow_links(false)
        .max_open(32)
        .into_iter();
    while let Some(entry) = entries.next() {
        if cancelled() {
            return Ok(false);
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                result.warnings += 1;
                unreadable_directory = true;
                continue;
            }
        };
        if entry.depth() == 0 {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .expect("walked relative entry");
        if entry.file_name().to_string_lossy().starts_with('.')
            || retired.contains(&*relative.to_string_lossy())
        {
            if entry.file_type().is_dir() {
                entries.skip_current_dir();
            }
            continue;
        }
        if entry.file_type().is_dir()
            && entry.depth() == 2
            && relative.starts_with("Library")
            && Uuid::parse_str(&entry.file_name().to_string_lossy()).is_ok()
        {
            match bundle_primary(entry.path()) {
                Ok(Some(primary)) => {
                    entries.skip_current_dir();
                    let document = relative.join(primary);
                    scan_file(db, root, &document, Some(relative), &mut seen, &mut result)?;
                    progress(&result);
                    continue;
                }
                Ok(None) => {}
                Err(_) => {
                    entries.skip_current_dir();
                    result.warnings += 1;
                    unreadable_directory = true;
                    continue;
                }
            }
        }
        if entry.file_type().is_file() && is_markdown(relative) {
            scan_file(db, root, relative, None, &mut seen, &mut result)?;
            progress(&result);
        }
    }
    if cancelled() {
        return Ok(false);
    }
    if !unreadable_directory {
        let existing = {
            let mut statement =
                db.prepare("SELECT row_id, relative_path FROM articles WHERE available = 1")?;
            let rows = statement.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (id, path) in existing {
            if !seen.contains(&path) {
                transaction.execute("UPDATE articles SET available = 0 WHERE row_id = ?1", [id])?;
                transaction.execute("DELETE FROM articles_fts WHERE rowid = ?1", [id])?;
            }
        }
        transaction.commit()?;
    }
    progress(&result);
    Ok(true)
}

fn bundle_primary(root: &Path) -> io::Result<Option<PathBuf>> {
    let marker = root.join(BUNDLE_MARKER);
    match fs::symlink_metadata(&marker) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
        Ok(metadata) if !metadata.is_file() || metadata.len() > 8192 => {
            return Err(io::Error::other("Invalid Folio bundle marker."));
        }
        Ok(_) => {}
    }
    let primary = PathBuf::from(fs::read_to_string(marker)?);
    if !is_markdown(&primary) {
        return Err(io::Error::other("Invalid Folio document path."));
    }
    if primary
        .components()
        .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(io::Error::other("Invalid Folio document path."));
    }
    Ok(Some(primary))
}

fn scan_file(
    db: &mut Connection,
    root: &Path,
    relative: &Path,
    bundle: Option<&Path>,
    seen: &mut HashSet<String>,
    progress: &mut ScanProgress,
) -> Result<(), Error> {
    let Some(path) = relative.to_str() else {
        progress.warnings += 1;
        return Ok(());
    };
    if let Err(error) = index_document(db, root, relative, bundle, None, true) {
        match error {
            Error::Storage(ref cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(()),
            Error::Storage(_) => {
                progress.warnings += 1;
                seen.insert(path.to_owned());
                return Ok(());
            }
            _ => return Err(error),
        }
    }
    seen.insert(path.to_owned());
    progress.files += 1;
    Ok(())
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis() as i64)
}

fn fingerprint(metadata: &Metadata) -> (String, String, i64) {
    let identity = format!("{}:{}", metadata.dev(), metadata.ino());
    let fingerprint = format!(
        "{identity}:{}:{}:{}:{}:{}",
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
        metadata.ctime(),
        metadata.ctime_nsec()
    );
    let modified = metadata.modified().map(millis).unwrap_or_default();
    (identity, fingerprint, modified)
}

pub struct Previous {
    pub row_id: i64,
    pub bundle: Option<String>,
}

pub fn duplicate(db: &Connection, document: &Document) -> Result<Option<Previous>, Error> {
    Ok(db
        .query_row(
            "SELECT row_id, managed_bundle FROM articles
         WHERE available = 1 AND ((?1 IS NOT NULL AND source_key = ?1) OR content_hash = ?2)
         ORDER BY (source_key IS ?1 AND ?1 IS NOT NULL) DESC, row_id LIMIT 1",
            params![document.source_key, document.hash],
            |row| {
                Ok(Previous {
                    row_id: row.get(0)?,
                    bundle: row.get(1)?,
                })
            },
        )
        .optional()?)
}

pub fn index_file(
    db: &mut Connection,
    root: &Path,
    relative: &Path,
    bundle: Option<&Path>,
    replacing: Option<Previous>,
) -> Result<(), Error> {
    index_document(db, root, relative, bundle, replacing, false)
}

fn index_document(
    db: &mut Connection,
    root: &Path,
    relative: &Path,
    bundle: Option<&Path>,
    replacing: Option<Previous>,
    detect_move: bool,
) -> Result<(), Error> {
    let path = relative.to_str().ok_or(Error::InvalidPath)?;
    let absolute = safe_file(root, relative).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Markdown file not found in this folder.",
        )
    })?;
    let metadata = absolute.metadata()?;
    let (identity, fingerprint, modified) = fingerprint(&metadata);
    let existing = db.query_row(
        "SELECT row_id, fingerprint, available, cover_candidates, cover_signature FROM articles WHERE relative_path = ?1",
        [path],
        |row| Ok(CachedArticle {
            row_id: row.get(0)?, fingerprint: row.get(1)?, available: row.get(2)?,
            candidates: row.get(3)?, cover_signature: row.get(4)?,
        }),
    ).optional()?;
    let root_path = bundle.map(|bundle| root.join(bundle));
    let asset_root = root_path.as_deref().unwrap_or(root);
    if let Some(cached) = existing
        .as_ref()
        .filter(|row| row.available && row.fingerprint.as_deref() == Some(&fingerprint))
    {
        let signature = cover_signature(asset_root, &cached.candidates);
        if signature != cached.cover_signature {
            let (cover_path, thumbnail) = indexed_cover(asset_root, bundle, &cached.candidates);
            db.execute(
                "UPDATE articles SET cover_path = ?2, thumbnail = ?3, cover_signature = ?4 WHERE row_id = ?1",
                params![cached.row_id, cover_path, thumbnail, signature],
            )?;
        }
        return Ok(());
    }
    let document = read_document(&absolute)?;
    let primary = if let Some(bundle) = bundle {
        relative
            .strip_prefix(bundle)
            .map_err(|_| Error::InvalidPath)?
    } else {
        relative
    };
    let candidates = cover_candidates(primary, &document);
    let cover_signature = cover_signature(asset_root, &candidates);
    let (cover_path, thumbnail) = indexed_cover(asset_root, bundle, &candidates);
    let managed_bundle = bundle.and_then(Path::to_str);
    let matching = match (existing, replacing.as_ref(), detect_move) {
        (Some(cached), _, _) => Some(cached.row_id),
        (None, Some(previous), _) => Some(previous.row_id),
        (None, None, false) => None,
        (None, None, true) => moved_article(
            db,
            root,
            &identity,
            &document.hash,
            document.source_key.as_deref(),
        )?,
    };
    let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row_id =
        if let Some(row_id) = matching {
            row_id
        } else {
            transaction.execute(
            "INSERT INTO articles (id, relative_path, title, imported_at) VALUES (?1, ?2, ?3, ?4)",
            params![Uuid::new_v4().to_string(), path, document.title, millis(SystemTime::now())],
        )?;
            transaction.last_insert_rowid()
        };
    transaction.execute(
        "UPDATE articles SET relative_path=?2, title=?3, author=?4, source_url=?5, source_key=?6, content_hash=?7,
         word_count=?8, cover_path=?9, thumbnail=?10, file_identity=?11, fingerprint=?12, modified_at=?13,
         managed_bundle=?14, cover_candidates=?15, cover_signature=?16, available=1 WHERE row_id=?1",
        params![row_id, path, document.title, document.author, document.source_url, document.source_key,
            document.hash, document.words, cover_path, thumbnail, identity, fingerprint, modified, managed_bundle, candidates, cover_signature],
    )?;
    transaction.execute("DELETE FROM articles_fts WHERE rowid = ?1", [row_id])?;
    transaction.execute(
        "INSERT INTO articles_fts (rowid, title, author, body) VALUES (?1, ?2, ?3, ?4)",
        params![row_id, document.title, document.author, document.body],
    )?;
    if let Some(previous) = replacing.and_then(|previous| previous.bundle) {
        transaction.execute(
            "INSERT OR IGNORE INTO retired_bundles (path) VALUES (?1)",
            [previous],
        )?;
    }
    transaction.execute(
        "DELETE FROM article_assets WHERE article_row = ?1",
        [row_id],
    )?;
    let prefix = managed_bundle
        .map(|path| format!("{path}/"))
        .unwrap_or_default();
    for candidate in candidates.lines() {
        transaction.execute(
            "INSERT OR IGNORE INTO article_assets(path, article_row) VALUES (?1, ?2)",
            params![format!("{prefix}{candidate}"), row_id],
        )?;
    }
    if let Some(bundle) = managed_bundle {
        transaction.execute("DELETE FROM pending_bundles WHERE path = ?1", [bundle])?;
    }
    transaction.commit()?;
    Ok(())
}

struct CachedArticle {
    row_id: i64,
    fingerprint: Option<String>,
    available: bool,
    candidates: String,
    cover_signature: String,
}

fn cover_signature(root: &Path, candidates: &str) -> String {
    if candidates.is_empty() {
        return String::new();
    }
    let mut state = DefaultHasher::new();
    for candidate in candidates.lines() {
        candidate.hash(&mut state);
        safe_file(root, Path::new(candidate))
            .and_then(|file| file.metadata().ok())
            .map(|metadata| fingerprint(&metadata).1)
            .hash(&mut state);
    }
    format!("{:x}", state.finish())
}

fn indexed_cover(
    root: &Path,
    bundle: Option<&Path>,
    candidates: &str,
) -> (Option<String>, Option<String>) {
    let (path, thumbnail) = cover(root, candidates);
    let path = path.map(|path| {
        let path = if let Some(bundle) = bundle {
            bundle.join(path)
        } else {
            path
        };
        path.to_string_lossy().into_owned()
    });
    (path, thumbnail)
}

fn moved_article(
    db: &Connection,
    root: &Path,
    identity: &str,
    hash: &str,
    source_key: Option<&str>,
) -> Result<Option<i64>, Error> {
    let mut statement = db.prepare(
        "SELECT row_id, relative_path, (file_identity = ?1) IS TRUE FROM articles
         WHERE file_identity = ?1 OR content_hash = ?2 OR source_key = ?3
         ORDER BY (file_identity = ?1) IS TRUE DESC",
    )?;
    let rows = statement.query_map(params![identity, hash, source_key], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, bool>(2)?,
        ))
    })?;
    let mut candidate = None;
    let mut identity_match = false;
    for row in rows {
        let (id, path, exact) = row?;
        if identity_match && !exact {
            break;
        }
        if root.join(path).try_exists().unwrap_or(true) {
            continue;
        }
        if candidate.is_some() {
            return Ok(None);
        }
        candidate = Some(id);
        identity_match = exact;
    }
    Ok(candidate)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View {
    All,
    Inbox,
    Reading,
    Completed,
    Favorites,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    Imported,
    Modified,
    Title,
    LastOpened,
    SeriesPosition,
    CollectionOrder,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScopeKind {
    Topic,
    Collection,
    Series,
}

#[derive(Deserialize)]
pub struct Scope {
    kind: ScopeKind,
    id: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFilter {
    pub scope: Option<Scope>,
    pub tag_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cursor {
    key: String,
    row: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    id: String,
    title: String,
    author: Option<String>,
    minutes: u64,
    status: String,
    favorite: bool,
    thumbnail: Option<String>,
    source_url: Option<String>,
    series_part: Option<i32>,
    supplemental: bool,
    duplicate_part: bool,
}

#[derive(Serialize)]
pub struct Page {
    pub articles: Vec<Article>,
    pub next: Option<Cursor>,
    pub counts: [u64; 5],
}

pub fn library_page(
    db: &Connection,
    view: View,
    sort: Sort,
    cursor: Option<Cursor>,
    grouping: LibraryFilter,
) -> Result<Page, Error> {
    const PAGE_SIZE: usize = 36;
    let kind = grouping.scope.as_ref().map(|scope| scope.kind);
    let scope_id = grouping.scope.as_ref().map(|scope| &scope.id);
    let collection = matches!(kind, Some(ScopeKind::Collection));
    let series = matches!(kind, Some(ScopeKind::Series));
    let scope = match kind {
        Some(ScopeKind::Topic) => "EXISTS (WITH RECURSIVE tree(id) AS (
            SELECT id FROM topics WHERE id = ?1 UNION ALL SELECT t.id FROM topics t JOIN tree p ON t.parent_id = p.id
          ) SELECT 1 FROM article_topics m JOIN tree ON tree.id = m.topic_id WHERE m.article_id = a.id)",
        Some(ScopeKind::Collection) => "c.article_id IS NOT NULL",
        Some(ScopeKind::Series) => "s.article_id IS NOT NULL",
        None => "?1 IS NULL",
    };
    let joins = if collection {
        "LEFT JOIN collection_members c ON a.id = c.article_id AND c.collection_id = ?1"
    } else if series {
        "LEFT JOIN series_members s ON a.id = s.article_id AND s.series_id = ?1"
    } else {
        ""
    };
    let part = if series { "s.part" } else { "NULL" };
    let supplemental = if series { "s.supplemental" } else { "0" };
    let duplicate = if series {
        "(SELECT count(*) FROM series_members d JOIN articles da ON da.id = d.article_id
          WHERE d.series_id = s.series_id AND d.part = s.part AND da.available = 1) > 1"
    } else {
        "0"
    };
    let (key, direction, comparison) = match sort {
        Sort::Title | Sort::CollectionOrder if !collection => ("folio_fold(a.title)", "ASC", ">"),
        Sort::Title => ("folio_fold(a.title)", "ASC", ">"),
        Sort::Imported => ("printf('%020d', a.imported_at)", "DESC", "<"),
        Sort::Modified => ("printf('%020d', a.modified_at)", "DESC", "<"),
        Sort::LastOpened => ("coalesce(r.last_opened_at, '')", "DESC", "<"),
        Sort::CollectionOrder => ("printf('%020d', c.position)", "ASC", ">"),
        Sort::SeriesPosition if series => ("printf('%020d', s.part + 2147483648)", "ASC", ">"),
        Sort::SeriesPosition => ("printf('%020d', coalesce((SELECT min(m.part) + 2147483648 FROM series_members m WHERE m.article_id = a.id), 4294967296))", "ASC", ">"),
    };
    let filter = match view {
        View::All => "1",
        View::Inbox => "status = 'unread'",
        View::Reading => "status = 'reading'",
        View::Completed => "status = 'completed'",
        View::Favorites => "favorite = 1",
    };
    let scope_filter = format!("a.available = 1 AND ({scope}) AND
        (?2 IS NULL OR EXISTS (SELECT 1 FROM article_tags t WHERE t.tag_id = ?2 AND t.article_id = a.id))");
    let counts = db.query_row(
        &format!("SELECT count(*), coalesce(sum(coalesce(r.status, 'unread') = 'unread'), 0),
         coalesce(sum(r.status = 'reading'), 0), coalesce(sum(r.status = 'completed'), 0),
         coalesce(sum(r.favorite = 1), 0)
         FROM articles a LEFT JOIN reading_state r ON r.article_id = a.id {joins} WHERE {scope_filter}"),
        params![scope_id, grouping.tag_id],
        |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?]),
    )?;
    let sql = format!(
        "WITH entries AS (
           SELECT a.row_id, a.id, a.title, a.author, max(1, (a.word_count+219)/220) AS minutes,
             coalesce(r.status, 'unread') AS status, coalesce(r.favorite, 0) AS favorite,
             a.thumbnail, a.source_url, {key} AS sort_key, {part} AS series_part,
             {supplemental} AS supplemental, {duplicate} AS duplicate_part
           FROM articles a LEFT JOIN reading_state r ON r.article_id = a.id {joins} WHERE {scope_filter}
         )
         SELECT * FROM entries WHERE ({filter}) AND
          (?3 IS NULL OR (sort_key, row_id) {comparison} (?3, ?4))
         ORDER BY sort_key {direction}, row_id {direction} LIMIT ?5"
    );
    let mut statement = db.prepare(&sql)?;
    let rows = statement.query_map(
        params![
            scope_id,
            grouping.tag_id,
            cursor.as_ref().map(|cursor| &cursor.key),
            cursor.as_ref().map(|cursor| cursor.row),
            PAGE_SIZE + 1
        ],
        |row| {
            Ok((
                Article {
                    id: row.get(1)?,
                    title: row.get(2)?,
                    author: row.get(3)?,
                    minutes: row.get(4)?,
                    status: row.get(5)?,
                    favorite: row.get(6)?,
                    thumbnail: row.get(7)?,
                    source_url: row.get(8)?,
                    series_part: row.get(10)?,
                    supplemental: row.get(11)?,
                    duplicate_part: row.get(12)?,
                },
                Cursor {
                    row: row.get(0)?,
                    key: row.get(9)?,
                },
            ))
        },
    )?;
    let mut articles = Vec::with_capacity(PAGE_SIZE);
    let mut next = None;
    let mut last = None;
    for row in rows {
        let (article, cursor) = row?;
        if articles.len() == PAGE_SIZE {
            next = last;
            break;
        }
        last = Some(cursor);
        articles.push(article);
    }
    Ok(Page {
        articles,
        next,
        counts,
    })
}

/// Reconcile only the paths and directory subtrees reported by the watcher.
pub fn reconcile_paths(
    db: &mut Connection,
    root: &Path,
    paths: impl IntoIterator<Item = PathBuf>,
) -> Result<(), Error> {
    fs::read_dir(root)?;
    let retired: HashSet<String> = {
        let mut query = db.prepare("SELECT path FROM retired_bundles")?;
        let rows = query.query_map([], |row| row.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let mut paths: Vec<_> = paths.into_iter().filter(|path| !hidden(path)).collect();
    paths.sort_by_key(|path| path.components().count());
    let mut scopes: Vec<PathBuf> = Vec::new();
    for path in paths {
        if !scopes.iter().any(|parent| path.starts_with(parent)) {
            scopes.push(path);
        }
    }
    let mut documents = std::collections::BTreeMap::new();
    let mut previous = HashSet::new();
    for relative in scopes {
        let Some(prefix) = relative.to_str() else {
            continue;
        };
        let descendants = format!("{prefix}/");
        let tracked = {
            let mut query = db.prepare(
                "SELECT relative_path FROM articles WHERE available = 1 AND
                 (relative_path = ?1 OR (relative_path >= ?2 AND relative_path < ?3))
                 UNION SELECT a.relative_path FROM article_assets x JOIN articles a ON a.row_id = x.article_row
                 WHERE a.available = 1 AND (x.path = ?1 OR (x.path >= ?2 AND x.path < ?3))",
            )?;
            // '/' is followed by '0' in the byte ordering used by SQLite BINARY.
            let high = format!("{prefix}0");
            let rows = query.query_map(params![prefix, descendants, high], |row| {
                row.get::<_, String>(0)
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for path in tracked {
            let path = PathBuf::from(path);
            previous.insert(path.clone());
            add_document(root, &path, &retired, &mut documents);
        }
        let absolute = root.join(&relative);
        if !absolute.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            add_document(root, &relative, &retired, &mut documents);
            continue;
        }
        if recognized_bundle(root, &relative).is_some() {
            add_document(root, &relative, &retired, &mut documents);
            continue;
        }
        let Ok(canonical) = absolute.canonicalize() else {
            continue;
        };
        if !canonical.starts_with(root) || canonical != absolute {
            continue;
        }
        let mut walk = WalkDir::new(&absolute)
            .follow_links(false)
            .max_open(32)
            .into_iter();
        while let Some(entry) = walk.next() {
            let Ok(entry) = entry else { continue };
            let Ok(path) = entry.path().strip_prefix(root) else {
                continue;
            };
            if hidden(path) || retired.contains(&*path.to_string_lossy()) {
                if entry.file_type().is_dir() {
                    walk.skip_current_dir();
                }
                continue;
            }
            if entry.file_type().is_dir() && recognized_bundle(root, path).is_some() {
                add_document(root, path, &retired, &mut documents);
                walk.skip_current_dir();
            } else if entry.file_type().is_file() {
                add_document(root, path, &retired, &mut documents);
            }
        }
    }

    // Index new names before retiring the old paths, so file identity can preserve article IDs.
    let mut seen = HashSet::new();
    let mut progress = ScanProgress {
        files: 0,
        warnings: 0,
    };
    for (path, bundle) in documents {
        scan_file(db, root, &path, bundle.as_deref(), &mut seen, &mut progress)?;
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for path in previous {
        if seen.contains(&*path.to_string_lossy()) {
            continue;
        }
        let absolute = root.join(&path);
        let gone = match absolute.symlink_metadata() {
            Ok(metadata) => !metadata.is_file(),
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        };
        if gone {
            if let Some(path) = path.to_str() {
                tx.execute(
                    "DELETE FROM articles_fts WHERE rowid IN (SELECT row_id FROM articles WHERE relative_path = ?1 AND available = 1)",
                    [path],
                )?;
                tx.execute(
                    "UPDATE articles SET available = 0 WHERE relative_path = ?1",
                    [path],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

fn hidden(path: &Path) -> bool {
    path.components().any(|part| match part {
        std::path::Component::Normal(name) => name.to_string_lossy().starts_with('.'),
        _ => true,
    })
}

fn recognized_bundle(root: &Path, path: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut components = path.components();
    if components.next()?.as_os_str() != "Library" {
        return None;
    }
    let segment = components.next()?.as_os_str();
    Uuid::parse_str(segment.to_str()?).ok()?;
    let bundle = Path::new("Library").join(segment);
    let absolute = root.join(&bundle);
    if !absolute.symlink_metadata().ok()?.is_dir() || absolute.canonicalize().ok()? != absolute {
        return None;
    }
    let article = bundle_primary(&absolute).ok()??;
    Some((bundle, article))
}

fn add_document(
    root: &Path,
    path: &Path,
    retired: &HashSet<String>,
    documents: &mut std::collections::BTreeMap<PathBuf, Option<PathBuf>>,
) {
    if let Some((bundle, article)) = recognized_bundle(root, path) {
        if !retired.contains(&*bundle.to_string_lossy()) {
            documents.insert(bundle.join(article), Some(bundle));
        }
    } else if is_markdown(path)
        && safe_file(root, path).is_some()
        && !path
            .ancestors()
            .any(|path| retired.contains(&*path.to_string_lossy()))
    {
        documents.insert(path.to_owned(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Repository;

    #[test]
    fn reconciles_moves_edits_and_deletions_without_losing_reading_state() {
        let storage = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(root.path(), false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        let initial = vault.path.join("initial.md");
        let renamed = vault.path.join("renamed.md");
        fs::write(&initial, "# Initial\n\nRouting").unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let id: String = db
            .query_row("SELECT id FROM articles", [], |row| row.get(0))
            .unwrap();
        db.execute(
            "INSERT INTO reading_state (article_id, status, favorite) VALUES (?1, 'reading', 1)",
            [&id],
        )
        .unwrap();

        fs::rename(initial, &renamed).unwrap();
        fs::write(&renamed, "# Edited\n\nStorage").unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let reading = library_page(
            &db,
            View::Reading,
            Sort::Title,
            None,
            LibraryFilter::default(),
        )
        .unwrap();
        assert_eq!(reading.counts, [1, 0, 1, 0, 1]);
        assert_eq!(reading.articles[0].id, id);
        assert_eq!(reading.articles[0].title, "Edited");

        fs::remove_file(renamed).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let fts: u64 = db
            .query_row("SELECT count(*) FROM articles_fts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fts, 0);
        let favorite: bool = db
            .query_row(
                "SELECT favorite FROM reading_state WHERE article_id = ?1",
                [&id],
                |row| row.get(0),
            )
            .unwrap();
        assert!(favorite);
    }

    #[test]
    fn paginates_equal_sort_keys_without_duplicates() {
        let storage = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(root.path(), false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        for index in 0..40 {
            fs::write(vault.path.join(format!("{index}.md")), "# Same title").unwrap();
        }
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let first =
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default()).unwrap();
        let second = library_page(
            &db,
            View::All,
            Sort::Title,
            first.next,
            LibraryFilter::default(),
        )
        .unwrap();
        assert_eq!(first.articles.len(), 36);
        assert_eq!(second.articles.len(), 4);
        assert!(second.next.is_none());
        let ids: HashSet<_> = first
            .articles
            .iter()
            .chain(&second.articles)
            .map(|article| &article.id)
            .collect();
        assert_eq!(ids.len(), 40);
    }

    #[test]
    fn refreshes_thumbnails_when_an_asset_changes_without_a_markdown_edit() {
        let storage = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(root.path(), false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        let cover = vault.path.join("cover.png");
        fs::write(vault.path.join("note.md"), "# Note\n\n![Cover](cover.png)").unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        assert!(
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default())
                .unwrap()
                .articles[0]
                .thumbnail
                .is_none()
        );
        fs::write(&cover, include_bytes!("../icons/icon.png")).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        assert!(
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default())
                .unwrap()
                .articles[0]
                .thumbnail
                .is_some()
        );
        fs::remove_file(cover).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        assert!(
            library_page(&db, View::All, Sort::Title, None, LibraryFilter::default())
                .unwrap()
                .articles[0]
                .thumbnail
                .is_none()
        );
    }
}
