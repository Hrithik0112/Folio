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
    if let Err(error) = index_file(db, root, relative, bundle, None) {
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
    let matching = match (existing, replacing.as_ref(), bundle) {
        (Some(cached), _, _) => Some(cached.row_id),
        (None, Some(previous), _) => Some(previous.row_id),
        (None, None, Some(_)) => None,
        (None, None, None) => moved_article(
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
         WHERE managed_bundle IS NULL AND (file_identity = ?1 OR content_hash = ?2 OR source_key = ?3)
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
) -> Result<Page, Error> {
    const PAGE_SIZE: usize = 36;
    let (key, direction, comparison) = match sort {
        Sort::Title => ("lower(a.title)", "ASC", ">"),
        Sort::Imported => ("printf('%020d', a.imported_at)", "DESC", "<"),
        Sort::Modified => ("printf('%020d', a.modified_at)", "DESC", "<"),
        Sort::LastOpened => ("coalesce(r.last_opened_at, '')", "DESC", "<"),
    };
    let filter = match view {
        View::All => "1",
        View::Inbox => "status = 'unread'",
        View::Reading => "status = 'reading'",
        View::Completed => "status = 'completed'",
        View::Favorites => "favorite = 1",
    };
    let counts = db.query_row(
        "SELECT count(*), coalesce(sum(coalesce(r.status, 'unread') = 'unread'), 0),
         coalesce(sum(r.status = 'reading'), 0), coalesce(sum(r.status = 'completed'), 0),
         coalesce(sum(r.favorite = 1), 0)
         FROM articles a LEFT JOIN reading_state r ON r.article_id = a.id WHERE a.available = 1",
        [],
        |row| {
            Ok([
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ])
        },
    )?;
    let sql = format!(
        "WITH entries AS (
           SELECT a.row_id, a.id, a.title, a.author, max(1, (a.word_count+219)/220) AS minutes,
             coalesce(r.status, 'unread') AS status, coalesce(r.favorite, 0) AS favorite,
             a.thumbnail, a.source_url, {key} AS sort_key
           FROM articles a LEFT JOIN reading_state r ON r.article_id = a.id WHERE a.available = 1
         )
         SELECT * FROM entries WHERE ({filter}) AND
          (?1 IS NULL OR (sort_key, row_id) {comparison} (?1, ?2))
         ORDER BY sort_key {direction}, row_id {direction} LIMIT ?3"
    );
    let mut statement = db.prepare(&sql)?;
    let rows = statement.query_map(
        params![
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
        let reading = library_page(&db, View::Reading, Sort::Title, None).unwrap();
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
        let first = library_page(&db, View::All, Sort::Title, None).unwrap();
        let second = library_page(&db, View::All, Sort::Title, first.next).unwrap();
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
        assert!(library_page(&db, View::All, Sort::Title, None)
            .unwrap()
            .articles[0]
            .thumbnail
            .is_none());
        fs::write(&cover, include_bytes!("../icons/icon.png")).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        assert!(library_page(&db, View::All, Sort::Title, None)
            .unwrap()
            .articles[0]
            .thumbnail
            .is_some());
        fs::remove_file(cover).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        assert!(library_page(&db, View::All, Sort::Title, None)
            .unwrap()
            .articles[0]
            .thumbnail
            .is_none());
    }
}
