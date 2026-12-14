use std::{
    collections::VecDeque,
    fs::File,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::{ImageFormat, ImageReader};
use pulldown_cmark::{Event, Options, Parser, Tag};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{ipc::Response, AppHandle, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;
use url::Url;
use uuid::Uuid;

use crate::{
    db::Vault,
    document::{local_reference, read_source, reader_markdown, safe_file},
    error::{CommandError, Error},
    AppState,
};

const MAX_SESSIONS: usize = 8;
const MAX_IMAGES: usize = 2_048;
const IMAGE_BYTES: u64 = 24 * 1024 * 1024;
const IMAGE_DIMENSION: u32 = 8192;
const IMAGE_PIXELS: u64 = 32 * 1024 * 1024;

#[derive(Default)]
pub struct ReaderSessions {
    sessions: Mutex<VecDeque<Arc<Session>>>,
    image_read: Mutex<()>,
}

struct Session {
    key: String,
    vault_id: String,
    article_id: String,
    root: PathBuf,
    vault_path: PathBuf,
    assets: Vec<PathBuf>,
}

impl ReaderSessions {
    fn insert(&self, session: Session) -> Result<String, Error> {
        let mut sessions = self.sessions.lock().map_err(|_| Error::Worker)?;
        let key = session.key.clone();
        sessions.push_front(Arc::new(session));
        sessions.truncate(MAX_SESSIONS);
        Ok(key)
    }

    fn get(&self, key: &str) -> Result<Arc<Session>, Error> {
        let sessions = self.sessions.lock().map_err(|_| Error::Worker)?;
        sessions
            .iter()
            .find(|session| session.key == key)
            .cloned()
            .ok_or(Error::ArticleUnavailable)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Anchor {
    block: Option<String>,
    heading: Option<String>,
    quote: Option<String>,
    character: Option<u32>,
    fraction: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingState {
    status: String,
    progress: f64,
    anchor: Option<Anchor>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadingUpdate {
    progress: f64,
    anchor: Option<Anchor>,
    started: bool,
    completed: Option<bool>,
}

#[derive(Serialize)]
struct Asset {
    reference: String,
    index: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderArticle {
    session: String,
    title: String,
    author: Option<String>,
    minutes: u64,
    source_url: Option<String>,
    markdown: String,
    source_hash: String,
    assets: Vec<Asset>,
    reading: ReadingState,
}

struct ArticleRow {
    title: String,
    author: Option<String>,
    minutes: u64,
    source_url: Option<String>,
    path: String,
    bundle: Option<String>,
    reading: ReadingState,
}

fn active_vault(state: &AppState, expected: &str) -> Result<Vault, Error> {
    state
        .repository
        .lock()
        .map_err(|_| Error::Worker)?
        .active()?
        .filter(|vault| vault.available && vault.id == expected)
        .ok_or(Error::ArticleUnavailable)
}

fn library(state: &AppState, id: &str) -> Result<Connection, Error> {
    state
        .repository
        .lock()
        .map_err(|_| Error::Worker)?
        .library(id)
}

fn lookup(db: &Connection, article_id: &str) -> Result<ArticleRow, Error> {
    db.query_row(
        "SELECT a.title, a.author, max(1, (a.word_count + 219) / 220), a.source_url,
         a.relative_path, a.managed_bundle, coalesce(r.status, 'unread'), coalesce(r.progress, 0),
         r.anchor_json FROM articles a LEFT JOIN reading_state r ON r.article_id = a.id
         WHERE a.id = ?1 AND a.available = 1",
        [article_id],
        |row| {
            let anchor = row
                .get::<_, Option<String>>(8)?
                .and_then(|value| serde_json::from_str(&value).ok());
            Ok(ArticleRow {
                title: row.get(0)?,
                author: row.get(1)?,
                minutes: row.get(2)?,
                source_url: row.get(3)?,
                path: row.get(4)?,
                bundle: row.get(5)?,
                reading: ReadingState {
                    status: row.get(6)?,
                    progress: row.get(7)?,
                    anchor,
                },
            })
        },
    )
    .optional()?
    .ok_or(Error::ArticleUnavailable)
}

fn open_article(
    vault: &Vault,
    db: &Connection,
    sessions: &ReaderSessions,
    article_id: &str,
    known_source_hash: Option<&str>,
) -> Result<Option<ReaderArticle>, Error> {
    let row = lookup(db, article_id)?;
    let path = Path::new(&row.path);
    let absolute = safe_file(&vault.path, path).ok_or(Error::ArticleUnavailable)?;
    let source = read_source(&absolute).map_err(|_| Error::ArticleUnavailable)?;
    let source_hash = STANDARD.encode(Sha256::digest(source.as_bytes()));
    if known_source_hash == Some(source_hash.as_str()) {
        return Ok(None);
    }
    let markdown = reader_markdown(&source);
    let (root, relative) = if let Some(bundle) = row.bundle.as_deref() {
        (
            vault.path.join(bundle),
            path.strip_prefix(bundle)
                .map_err(|_| Error::ArticleUnavailable)?,
        )
    } else {
        (vault.path.clone(), path)
    };

    let mut assets = Vec::new();
    let mut paths = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for event in Parser::new_ext(
        markdown,
        Options::ENABLE_GFM
            | Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_STRIKETHROUGH,
    ) {
        let Event::Start(Tag::Image { dest_url, .. }) = event else {
            continue;
        };
        if let Some(path) = local_reference(relative, &dest_url) {
            if !seen.insert(dest_url.clone()) {
                continue;
            }
            assets.push(Asset {
                reference: dest_url.into_string(),
                index: paths.len(),
            });
            paths.push(path);
            if assets.len() == MAX_IMAGES {
                break;
            }
        }
    }

    db.execute(
        "INSERT INTO reading_state (article_id, last_opened_at)
         VALUES (?1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         ON CONFLICT(article_id) DO UPDATE SET last_opened_at = excluded.last_opened_at",
        [article_id],
    )?;
    let session = sessions.insert(Session {
        key: Uuid::new_v4().to_string(),
        vault_id: vault.id.clone(),
        article_id: article_id.to_owned(),
        root,
        vault_path: vault.path.clone(),
        assets: paths,
    })?;
    Ok(Some(ReaderArticle {
        session,
        title: row.title,
        author: row.author,
        minutes: row.minutes,
        source_url: row.source_url,
        markdown: markdown.to_owned(),
        source_hash,
        assets,
        reading: row.reading,
    }))
}

#[tauri::command]
pub async fn get_reader_article(
    app: AppHandle,
    vault_id: String,
    article_id: String,
    known_source_hash: Option<String>,
) -> Result<Option<ReaderArticle>, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let vault = active_vault(&state, &vault_id)?;
        open_article(
            &vault,
            &library(&state, &vault.id)?,
            &state.reader,
            &article_id,
            known_source_hash.as_deref(),
        )
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

fn load_image(session: &Session, index: usize) -> Result<Vec<u8>, Error> {
    let path = session
        .assets
        .get(index)
        .and_then(|path| safe_file(&session.root, path))
        .ok_or(Error::ImageUnavailable)?;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(IMAGE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| Error::ImageUnavailable)?;
    if bytes.len() as u64 > IMAGE_BYTES {
        return Err(Error::ImageUnavailable);
    }
    let format = image::guess_format(&bytes).map_err(|_| Error::ImageUnavailable)?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP
    ) {
        return Err(Error::ImageUnavailable);
    }
    let (width, height) = ImageReader::with_format(Cursor::new(&bytes), format)
        .into_dimensions()
        .map_err(|_| Error::ImageUnavailable)?;
    if width == 0
        || height == 0
        || width > IMAGE_DIMENSION
        || height > IMAGE_DIMENSION
        || u64::from(width) * u64::from(height) > IMAGE_PIXELS
    {
        return Err(Error::ImageUnavailable);
    }
    Ok(bytes)
}

#[tauri::command]
pub async fn get_reader_image(
    app: AppHandle,
    session: String,
    index: usize,
) -> Result<Response, CommandError> {
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let session = state.reader.get(&session)?;
        if active_vault(&state, &session.vault_id)?.path != session.vault_path {
            return Err(Error::ImageUnavailable);
        }
        let _guard = state.reader.image_read.lock().map_err(|_| Error::Worker)?;
        load_image(&session, index)
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(Response::new(bytes))
}

fn valid_anchor(anchor: &Anchor) -> bool {
    (0.0..=1.0).contains(&anchor.fraction)
        && anchor.block.as_ref().is_none_or(|value| value.len() <= 192)
        && anchor
            .heading
            .as_ref()
            .is_none_or(|value| value.len() <= 512)
        && anchor.quote.as_ref().is_none_or(|value| value.len() <= 256)
        && anchor
            .character
            .is_none_or(|value| value <= 20 * 1024 * 1024)
}

pub fn valid_saved_anchor(raw: &str) -> bool {
    raw.len() <= 4096
        && serde_json::from_str::<Anchor>(raw).is_ok_and(|anchor| valid_anchor(&anchor))
}

fn save_reading(db: &Connection, id: &str, update: ReadingUpdate) -> Result<ReadingState, Error> {
    if !update.progress.is_finite()
        || !(0.0..=1.0).contains(&update.progress)
        || update
            .anchor
            .as_ref()
            .is_some_and(|anchor| !valid_anchor(anchor))
    {
        return Err(Error::InvalidPosition);
    }
    let anchor = update
        .anchor
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| Error::InvalidPosition)?;
    db.query_row(
        "UPDATE reading_state
         SET progress = ?2, anchor_json = ?3,
             status = CASE
                WHEN ?5 = 1 THEN 'completed'
                WHEN ?5 = 0 THEN CASE WHEN ?2 > 0 THEN 'reading' ELSE 'unread' END
                WHEN status = 'unread' AND ?4 THEN 'reading'
                ELSE status END,
             completed_at = CASE
                WHEN ?5 = 1 THEN coalesce(completed_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                WHEN ?5 = 0 THEN NULL ELSE completed_at END
         WHERE article_id = ?1 RETURNING status",
        params![
            id,
            update.progress,
            anchor,
            update.started,
            update.completed
        ],
        |row| {
            Ok(ReadingState {
                status: row.get(0)?,
                progress: update.progress,
                anchor: update.anchor,
            })
        },
    )
    .map_err(Error::from)
}

#[tauri::command]
pub async fn save_reader_position(
    app: AppHandle,
    session: String,
    update: ReadingUpdate,
) -> Result<ReadingState, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let session = state.reader.get(&session)?;
        save_reading(
            &library(&state, &session.vault_id)?,
            &session.article_id,
            update,
        )
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

fn external_url(value: &str) -> Result<Url, Error> {
    let url = Url::parse(value).map_err(|_| Error::OpenLink)?;
    if matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
    {
        Ok(url)
    } else {
        Err(Error::OpenLink)
    }
}

#[tauri::command]
pub fn open_reader_link(app: AppHandle, url: String) -> Result<(), CommandError> {
    let url = external_url(&url)?;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| Error::OpenLink)?;
    Ok(())
}

#[tauri::command]
pub fn copy_reader_code(app: AppHandle, text: String) -> Result<(), CommandError> {
    if text.len() as u64 > crate::document::MARKDOWN_LIMIT {
        return Err(Error::Clipboard.into());
    }
    app.clipboard()
        .write_text(text)
        .map_err(|_| Error::Clipboard)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Repository,
        library::reconcile,
        organization::{self, Change, Group},
        search::search,
    };
    use std::fs;

    #[test]
    fn reads_only_registered_local_images_and_restores_the_saved_anchor() {
        let storage = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(folder.path(), false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        let images = vault.path.join("nested").join("images");
        fs::create_dir_all(&images).unwrap();
        let thumbnail = include_bytes!("../icons/icon.png");
        fs::write(images.join("reader diagram.png"), thumbnail).unwrap();
        fs::write(images.join("other.png"), thumbnail).unwrap();
        let source_path = vault.path.join("nested/reader.md");
        let source = concat!(
            "---\ntitle: Local reading\n---\n",
            "## Diagram\n\n![Image](images/reader%20diagram.png)\n\n",
            "![Remote](https://example.invalid/image.png)\n\n",
            "![Missing](images/missing.png)\n\n",
            "A paragraph for position restoration.\n",
        );
        fs::write(&source_path, source).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        assert_eq!(search(&db, "restoration", None).unwrap().hits.len(), 1);
        let id: String = db
            .query_row("SELECT id FROM articles", [], |row| row.get(0))
            .unwrap();
        let sessions = ReaderSessions::default();
        let opened = open_article(&vault, &db, &sessions, &id, None)
            .unwrap()
            .unwrap();
        db.execute(
            "UPDATE reading_state SET last_opened_at = 'previous-open' WHERE article_id = ?1",
            [&id],
        )
        .unwrap();
        assert!(
            open_article(&vault, &db, &sessions, &id, Some(&opened.source_hash))
                .unwrap()
                .is_none()
        );
        let last_opened: String = db
            .query_row(
                "SELECT last_opened_at FROM reading_state WHERE article_id = ?1",
                [&id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(last_opened, "previous-open");
        assert!(opened.markdown.starts_with("## Diagram"));
        assert_eq!(opened.assets.len(), 2);
        assert_eq!(opened.reading.status, "unread");
        let session = sessions.get(&opened.session).unwrap();
        assert_eq!(load_image(&session, 0).unwrap(), thumbnail);
        assert!(load_image(&session, 1).is_err());
        assert!(load_image(&session, 2).is_err());

        let anchor = Anchor {
            block: Some("p-110-3".into()),
            heading: Some("diagram".into()),
            quote: Some("position restoration".into()),
            character: Some(16),
            fraction: 0.4,
        };
        let reading = save_reading(
            &db,
            &id,
            ReadingUpdate {
                progress: 0.6,
                anchor: Some(anchor),
                started: true,
                completed: None,
            },
        )
        .unwrap();
        assert_eq!(reading.status, "reading");

        let series_id = organization::apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Series,
                id: None,
                name: "Local series".into(),
            },
        )
        .unwrap()
        .unwrap();
        organization::apply(
            &mut db,
            Change::AssignSeries {
                article_id: id.clone(),
                series_id: series_id.clone(),
                part: Some(7),
                supplemental: false,
            },
        )
        .unwrap();
        organization::apply(
            &mut db,
            Change::ToggleFavorite {
                article_id: id.clone(),
            },
        )
        .unwrap();
        drop(db);
        drop(repository);
        drop(sessions);

        let repository = Repository::open(storage.path()).unwrap();
        let vault = repository.restore().unwrap().unwrap();
        let db = repository.library(&vault.id).unwrap();
        let sessions = ReaderSessions::default();
        let reopened = open_article(&vault, &db, &sessions, &id, None)
            .unwrap()
            .unwrap();
        assert_eq!(reopened.reading.progress, 0.6);
        assert_eq!(
            reopened.reading.anchor.unwrap().quote.as_deref(),
            Some("position restoration")
        );
        let organizer =
            serde_json::to_value(organization::article_organization(&db, &id).unwrap()).unwrap();
        assert_eq!(organizer["favorite"], true);
        assert_eq!(organizer["series"][0]["seriesId"], series_id);
        assert_eq!(organizer["series"][0]["part"], 7);
        assert_eq!(fs::read_to_string(source_path).unwrap(), source);
        assert_eq!(
            fs::read(images.join("reader diagram.png")).unwrap(),
            thumbnail
        );
        let completed = save_reading(
            &db,
            &id,
            ReadingUpdate {
                progress: 0.6,
                anchor: None,
                started: true,
                completed: Some(true),
            },
        )
        .unwrap();
        assert_eq!(completed.status, "completed");
        let continuous = save_reading(
            &db,
            &id,
            ReadingUpdate {
                progress: 0.8,
                anchor: None,
                started: true,
                completed: None,
            },
        )
        .unwrap();
        assert_eq!(continuous.status, "completed");
        assert!(save_reading(
            &db,
            &id,
            ReadingUpdate {
                progress: -0.3,
                anchor: None,
                started: false,
                completed: None,
            }
        )
        .is_err());
    }

    #[test]
    fn managed_bundle_images_are_resolved_inside_that_bundle() {
        let storage = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(folder.path(), false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        let bundle = PathBuf::from("Library").join(Uuid::new_v4().to_string());
        fs::create_dir_all(vault.path.join(&bundle)).unwrap();
        fs::write(
            vault.path.join("Library/other.png"),
            include_bytes!("../icons/icon.png"),
        )
        .unwrap();
        fs::write(
            vault.path.join(&bundle).join(crate::library::BUNDLE_MARKER),
            "article.md",
        )
        .unwrap();
        fs::write(
            vault.path.join(&bundle).join("article.md"),
            "# Local\n\n![Outside bundle](../other.png)",
        )
        .unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let id: String = db
            .query_row("SELECT id FROM articles", [], |row| row.get(0))
            .unwrap();
        let article = open_article(&vault, &db, &ReaderSessions::default(), &id, None)
            .unwrap()
            .unwrap();
        assert!(article.assets.is_empty());
    }

    #[test]
    #[ignore = "requires FOLIO_EXTRACTED_EXPORT to point to an extracted exporter batch"]
    fn reads_local_diagrams_from_the_extracted_exporter_batch() {
        let storage = tempfile::tempdir().unwrap();
        let extracted = PathBuf::from(std::env::var_os("FOLIO_EXTRACTED_EXPORT").unwrap());
        let mut repository = Repository::open(storage.path()).unwrap();
        let vault = repository.select(&extracted, false).unwrap();
        let mut db = repository.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let mut statement = db
            .prepare("SELECT id FROM articles WHERE available = 1")
            .unwrap();
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(!ids.is_empty());
        let sessions = ReaderSessions::default();
        for id in ids {
            let article = open_article(&vault, &db, &sessions, &id, None)
                .unwrap()
                .unwrap();
            assert!(article.source_url.is_some());
            assert!(!article.assets.is_empty());
            let session = sessions.get(&article.session).unwrap();
            for asset in article.assets {
                assert!(!load_image(&session, asset.index).unwrap().is_empty());
            }
        }
    }

    #[test]
    #[ignore = "release profiling corpus"]
    fn profile_release_libraries() {
        use crate::library::{library_page, LibraryFilter, Sort, View};
        use std::time::{Duration, Instant};

        fn stats(group: &str, mut values: Vec<Duration>) {
            values.sort();
            let p = |fraction: usize| {
                values[(values.len() * fraction).div_ceil(100) - 1].as_secs_f64() * 1000.0
            };
            println!(
                "{group}: n={} p50={:.2}ms p95={:.2}ms",
                values.len(),
                p(50),
                p(95)
            );
        }

        const SAMPLES: usize = 20;
        for count in [1_000, 10_000] {
            let storage = tempfile::tempdir().unwrap();
            let folder = tempfile::tempdir().unwrap();
            let mut repository = Repository::open(storage.path()).unwrap();
            let vault = repository.select(folder.path(), false).unwrap();
            let mut db = repository.library(&vault.id).unwrap();
            let body = "Distributed storage relies on replication, durability, and predictable recovery across regions. ".repeat(30);
            for index in 0..count {
                let group = vault.path.join(format!("group-{:02}", index % 40));
                fs::create_dir_all(&group).unwrap();
                let image = if index % 10 == 0 {
                    "![Diagram](diagram.png)"
                } else {
                    ""
                };
                if index < 40 {
                    fs::write(
                        group.join("diagram.png"),
                        include_bytes!("../icons/icon.png"),
                    )
                    .unwrap();
                }
                fs::write(
                    group.join(format!("note-{index:05}.md")),
                    format!(
                        "# Note {index}

{body}

{image}"
                    ),
                )
                .unwrap();
            }
            let start = Instant::now();
            reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
            println!(
                "documents={count}, initial reconciliation={:.2}ms",
                start.elapsed().as_secs_f64() * 1000.0
            );
            let start = Instant::now();
            reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
            println!(
                "unchanged reconciliation={:.2}ms",
                start.elapsed().as_secs_f64() * 1000.0
            );

            let mut restore_times = Vec::new();
            let mut search_times = Vec::new();
            let mut page_times = Vec::new();
            let mut warm_times = Vec::new();
            let mut varied_times = Vec::new();
            let ids = {
                let mut q = db
                    .prepare("SELECT id FROM articles ORDER BY row_id LIMIT ?1")
                    .unwrap();
                let rows = q
                    .query_map([(SAMPLES + 1) as i64], |row| row.get::<_, String>(0))
                    .unwrap();
                rows.collect::<Result<Vec<_>, _>>().unwrap()
            };
            let reader = ReaderSessions::default();
            for article in &ids[1..] {
                let started = Instant::now();
                let reopened = Repository::open(storage.path()).unwrap();
                assert!(reopened.restore().unwrap().is_some());
                restore_times.push(started.elapsed());

                let started = Instant::now();
                assert_eq!(
                    crate::search::search(&db, "replication", None)
                        .unwrap()
                        .hits
                        .len(),
                    25
                );
                search_times.push(started.elapsed());

                let started = Instant::now();
                assert_eq!(
                    library_page(
                        &db,
                        View::All,
                        Sort::Imported,
                        None,
                        LibraryFilter::default()
                    )
                    .unwrap()
                    .articles
                    .len(),
                    36
                );
                page_times.push(started.elapsed());

                let started = Instant::now();
                open_article(&vault, &db, &reader, &ids[0], None)
                    .unwrap()
                    .unwrap();
                warm_times.push(started.elapsed());

                let started = Instant::now();
                open_article(&vault, &db, &reader, article, None)
                    .unwrap()
                    .unwrap();
                varied_times.push(started.elapsed());
            }
            stats("Registry/DB reopen", restore_times);
            stats("Ranked Rust query", search_times);
            stats("First library page", page_times);
            stats("Repeat native article open", warm_times);
            stats("Distinct native article open", varied_times);
        }
    }
}
