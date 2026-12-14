use std::{io::Write, path::Path};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use rusqlite::{params, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

use crate::{
    catalog_commands::active,
    error::{CommandError, Error},
};

pub const PER_ARTICLE: usize = 200;
const PAGE: usize = 40;
const MAX_EXPORT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Anchor {
    quote: String,
    prefix: String,
    suffix: String,
    start: u32,
    end: u32,
    heading: Option<String>,
    source_hash: String,
    repeated: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Color {
    Yellow,
    Green,
    Blue,
    Pink,
}

impl Color {
    fn as_str(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Pink => "pink",
        }
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Change {
    Create {
        article_id: String,
        anchor: Anchor,
        color: Color,
        note: String,
    },
    Update {
        id: String,
        color: Color,
        note: String,
    },
    Delete {
        id: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Annotation {
    #[serde(flatten)]
    saved: Saved,
    article_id: String,
    title: String,
    source_url: Option<String>,
    available: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Saved {
    id: String,
    anchor: Anchor,
    color: Color,
    note: String,
    created_at: String,
    updated_at: String,
}

impl Saved {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn valid(&self) -> bool {
        Uuid::parse_str(&self.id).is_ok()
            && self.anchor.valid()
            && valid_note(&self.note)
            && [&self.created_at, &self.updated_at]
                .into_iter()
                .all(|value| {
                    !value.is_empty() && value.len() <= 64 && !value.chars().any(char::is_control)
                })
    }

    pub fn restore(&self, db: &Connection, article: &str) -> Result<(), Error> {
        let inserted = db.execute(
            "INSERT INTO annotations(id, article_id, anchor_json, color, note, created_at, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
             WHERE (SELECT count(*) FROM annotations WHERE article_id = ?2) < ?8
             ON CONFLICT(id) DO NOTHING",
            params![self.id, article, encode(&self.anchor)?, self.color.as_str(), self.note, self.created_at, self.updated_at, PER_ARTICLE],
        )?;
        if inserted == 0
            && !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM annotations WHERE id = ?1 AND article_id = ?2)",
                params![self.id, article],
                |row| row.get::<_, bool>(0),
            )?
        {
            return Err(Error::Annotation(
                "This backup would exceed an article’s highlight limit or reuse a highlight ID.",
            ));
        }
        Ok(())
    }
}

impl Anchor {
    fn valid(&self) -> bool {
        let length = self.quote.encode_utf16().count();
        !self.quote.trim().is_empty()
            && length <= 2_000
            && self.end.checked_sub(self.start) == Some(length as u32)
            && [&self.quote, &self.prefix, &self.suffix]
                .iter()
                .all(|text| !text.contains('\0'))
            && self.prefix.encode_utf16().count() <= 64
            && self.suffix.encode_utf16().count() <= 64
            && self.source_hash.len() == 44
            && STANDARD
                .decode(&self.source_hash)
                .is_ok_and(|digest| digest.len() == 32)
            && self
                .heading
                .as_ref()
                .is_none_or(|value| value.len() <= 1024 && !value.contains('\0'))
    }
}

fn valid_note(note: &str) -> bool {
    note.encode_utf16().count() <= 8_000 && !note.contains('\0')
}

fn encode(value: &Anchor) -> Result<String, Error> {
    serde_json::to_string(value)
        .map_err(|_| Error::Annotation("Folio could not encode this highlight."))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    items: Vec<Annotation>,
    next: Option<u32>,
}

const SELECT: &str = "SELECT h.id, h.anchor_json, h.color, h.note, h.created_at, h.updated_at,
            a.id, a.title, a.source_url, a.available
     FROM annotations h JOIN articles a ON a.id = h.article_id
     WHERE (?1 IS NULL OR h.article_id = ?1)
       AND (?2 = '' OR instr(folio_fold(h.note), ?2) > 0
                    OR instr(folio_fold(json_extract(h.anchor_json, '$.quote')), ?2) > 0
                    OR instr(folio_fold(a.title), ?2) > 0)
     ORDER BY h.updated_at DESC, h.id DESC LIMIT ?3 OFFSET ?4";

fn saved(row: &Row<'_>) -> rusqlite::Result<Saved> {
    use rusqlite::{types::Type, Error::FromSqlConversionFailure};
    let anchor = serde_json::from_str(&row.get::<_, String>(1)?)
        .map_err(|error| FromSqlConversionFailure(1, Type::Text, Box::new(error)))?;
    let color = match row.get::<_, String>(2)?.as_str() {
        "yellow" => Color::Yellow,
        "green" => Color::Green,
        "blue" => Color::Blue,
        "pink" => Color::Pink,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(Saved {
        id: row.get(0)?,
        anchor,
        color,
        note: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
    })
}

pub fn for_backup(db: &Connection, article: &str) -> Result<Vec<Saved>, Error> {
    let mut query = db.prepare_cached(
        "SELECT id, anchor_json, color, note, created_at, updated_at
         FROM annotations WHERE article_id = ?1 ORDER BY id",
    )?;
    let rows = query.query_map([article], saved)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn row_annotation(row: &Row<'_>) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        saved: saved(row)?,
        article_id: row.get(6)?,
        title: row.get(7)?,
        source_url: row.get(8)?,
        available: row.get(9)?,
    })
}

fn search_term(query: &str) -> Result<String, Error> {
    if query.encode_utf16().count() > 200 {
        return Err(Error::Annotation(
            "Use 200 characters or fewer to search highlights.",
        ));
    }
    Ok(crate::organization::fold(query.trim()))
}

fn list(db: &Connection, article: Option<&str>, query: &str, offset: u32) -> Result<Page, Error> {
    let page_size = if article.is_some() { PER_ARTICLE } else { PAGE };
    let mut statement = db.prepare(SELECT)?;
    let mut items = statement
        .query_map(
            params![article, search_term(query)?, page_size + 1, offset],
            row_annotation,
        )?
        .collect::<Result<Vec<_>, _>>()?;
    let next = (items.len() > page_size).then(|| offset.saturating_add(page_size as u32));
    items.truncate(page_size);
    Ok(Page { items, next })
}

fn change(db: &mut Connection, change: Change) -> Result<(), Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match change {
        Change::Create {
            article_id,
            anchor,
            color,
            note,
        } => {
            if !anchor.valid() || !valid_note(&note) {
                return Err(Error::Annotation(
                    "Select up to 2,000 characters and enter a note of up to 8,000 characters.",
                ));
            }
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM articles WHERE id = ?1 AND available = 1)",
                [&article_id],
                |row| row.get(0),
            )?;
            if !exists {
                return Err(Error::ArticleUnavailable);
            }
            if tx.execute(
                "INSERT INTO annotations(id, article_id, anchor_json, color, note, created_at, updated_at)
                 SELECT ?1, ?2, ?3, ?4, ?5, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE (SELECT count(*) FROM annotations WHERE article_id = ?2) < ?6",
                params![Uuid::new_v4().to_string(), article_id, encode(&anchor)?, color.as_str(), note, PER_ARTICLE],
            )? == 0 {
                return Err(Error::Annotation("This article already has 200 highlights."));
            }
        }
        Change::Update { id, color, note } => {
            if !valid_note(&note) {
                return Err(Error::Annotation("Enter a note of up to 8,000 characters."));
            }
            if tx.execute(
                "UPDATE annotations SET color = ?2, note = ?3, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1",
                params![id, color.as_str(), note],
            )? == 0 {
                return Err(Error::Annotation("This highlight no longer exists."));
            }
        }
        Change::Delete { id } => {
            tx.execute("DELETE FROM annotations WHERE id = ?1", [id])?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn markdown_text(text: &str) -> String {
    text.chars().fold(String::new(), |mut escaped, character| {
        if character.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(character);
        escaped
    })
}

fn export(
    db: &Connection,
    path: &Path,
    article: Option<&str>,
    query: &str,
) -> Result<usize, Error> {
    let mut statement = db.prepare(SELECT)?;
    let term = search_term(query)?;
    let mut rows = statement.query(params![article, term, -1, 0])?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::InvalidPath)?)?;
    let header = "# Folio highlights\n";
    temp.write_all(header.as_bytes())?;
    let mut bytes = header.len();
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let item = row_annotation(row)?;
        let mut output = format!(
            "\n## {}\n\n",
            markdown_text(&item.title.split_whitespace().collect::<Vec<_>>().join(" "))
        );
        if let Some(url) = item
            .source_url
            .as_deref()
            .and_then(|value| url::Url::parse(value).ok())
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        {
            output.push_str(&format!("Source: <{url}>\n\n"));
        }
        for line in item.saved.anchor.quote.lines() {
            output.push_str(&format!("> {}\n", markdown_text(line)));
        }
        if !item.saved.note.trim().is_empty() {
            output.push_str("\n**Note**\n\n");
            for line in item.saved.note.lines() {
                output.push_str(&format!("{}\n", markdown_text(line)));
            }
        }
        bytes += output.len();
        if bytes > MAX_EXPORT_BYTES {
            return Err(Error::Annotation(
                "This export exceeds 32 MiB. Narrow your search and try again.",
            ));
        }
        temp.write_all(output.as_bytes())?;
        count += 1;
    }
    if count == 0 {
        return Err(Error::Annotation(
            "There are no matching highlights to export.",
        ));
    }
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            Error::Annotation("A file with that name already exists. Choose a new filename.")
        } else {
            error.error.into()
        }
    })?;
    Ok(count)
}

#[tauri::command]
pub async fn list_annotations(
    app: AppHandle,
    vault_id: String,
    article_id: Option<String>,
    query: String,
    offset: u32,
) -> Result<Page, CommandError> {
    active(app, vault_id, move |db, _, _| {
        list(db, article_id.as_deref(), &query, offset)
    })
    .await
}

#[tauri::command]
pub async fn change_annotation(
    app: AppHandle,
    vault_id: String,
    update: Change,
) -> Result<(), CommandError> {
    active(app, vault_id, move |db, _, _| change(db, update)).await
}

#[tauri::command]
pub async fn export_annotations(
    app: AppHandle,
    vault_id: String,
    article_id: Option<String>,
    query: String,
) -> Result<Option<usize>, CommandError> {
    let handle = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        let mut picker = handle
            .dialog()
            .file()
            .set_title("Export Folio Highlights")
            .set_file_name("Folio-highlights.md")
            .add_filter("Markdown", &["md"]);
        if let Some(window) = handle.get_webview_window("main") {
            picker = picker.set_parent(&window);
        }
        picker
            .blocking_save_file()
            .map(|path| path.into_path().map_err(|_| Error::InvalidPath))
            .transpose()
    })
    .await
    .map_err(|_| Error::Worker)??;
    let Some(path) = path else {
        return Ok(None);
    };
    active(app, vault_id, move |db, _, _| {
        export(db, &path, article_id.as_deref(), &query).map(Some)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backup, db::Repository, library::reconcile};
    use std::fs;

    #[test]
    fn round_trips_annotations_through_reopen_search_export_and_backup() {
        let storage = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let original = "# Queueing\n\nOne useful technical passage.\n";
        let source_path = source.path().join("queue.md");
        fs::write(&source_path, original).unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(source.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let article_id: String = db
            .query_row("SELECT id FROM articles", [], |row| row.get(0))
            .unwrap();
        db.execute(
            "UPDATE articles SET source_url = 'https://example.test/queue' WHERE id = ?1",
            [&article_id],
        )
        .unwrap();
        change(
            &mut db,
            Change::Create {
                article_id: article_id.clone(),
                anchor: Anchor {
                    quote: "useful technical".into(),
                    prefix: "Queueing One ".into(),
                    suffix: " passage.".into(),
                    start: 13,
                    end: 29,
                    heading: Some("queueing".into()),
                    source_hash: STANDARD.encode([0; 32]),
                    repeated: false,
                },
                color: Color::Yellow,
                note: "First note".into(),
            },
        )
        .unwrap();
        drop(db);
        drop(repo);

        let repo = Repository::open(storage.path()).unwrap();
        let vault = repo.restore().unwrap().unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        let page = list(&db, Some(&article_id), "USEFUL", 0).unwrap();
        let annotation_id = page.items[0].saved.id.clone();
        change(
            &mut db,
            Change::Update {
                id: annotation_id.clone(),
                color: Color::Green,
                note: "Edited note with <img> text".into(),
            },
        )
        .unwrap();
        assert_eq!(list(&db, None, "edited NOTE", 0).unwrap().items.len(), 1);
        let path = storage.path().join("highlights.md");
        assert_eq!(export(&db, &path, None, "edited").unwrap(), 1);
        let exported = fs::read_to_string(&path).unwrap();
        assert!(exported.contains("Source: <https://example.test/queue>"));
        assert!(exported.contains("> useful technical"));
        assert!(exported.contains(r"\<img\>"));
        assert!(export(&db, &path, None, "edited").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), exported);
        assert_eq!(fs::read_to_string(&source_path).unwrap(), original);

        let archive_path = storage.path().join("metadata.json");
        backup::write(&archive_path, &backup::capture(&mut db, &vault).unwrap()).unwrap();
        let archive = backup::read(&archive_path).unwrap();
        let copy = tempfile::tempdir().unwrap();
        let mut copy_repo = Repository::open(copy.path()).unwrap();
        let copy_vault = copy_repo.select(source.path(), false).unwrap();
        let mut copy_db = copy_repo.library(&copy_vault.id).unwrap();
        reconcile(&mut copy_db, &copy_vault.path, || false, |_| {}).unwrap();
        for _ in 0..2 {
            let plan = backup::preview(&mut copy_db, &copy_vault, &archive).unwrap();
            assert_eq!(
                backup::restore(
                    &mut copy_db,
                    &copy_vault,
                    &archive,
                    &plan,
                    backup::ConflictPolicy::KeepExisting
                )
                .unwrap(),
                1
            );
        }
        let restored = list(&copy_db, None, "technical", 0).unwrap();
        assert_eq!(restored.items.len(), 1);
        assert_eq!(restored.items[0].saved.id, annotation_id);
        assert_eq!(restored.items[0].saved.color.as_str(), "green");
        assert_ne!(restored.items[0].article_id, article_id);
        change(&mut db, Change::Delete { id: annotation_id }).unwrap();
        assert!(list(&db, None, "", 0).unwrap().items.is_empty());

        // A backup written before annotations existed still loads in the new version.
        let mut older = serde_json::to_value(backup::capture(&mut db, &vault).unwrap()).unwrap();
        older["version"] = 1.into();
        let older_path = storage.path().join("older.json");
        fs::write(&older_path, serde_json::to_vec(&older).unwrap()).unwrap();
        assert!(backup::read(&older_path).is_ok());
    }
}
