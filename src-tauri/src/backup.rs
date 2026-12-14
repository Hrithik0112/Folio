use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Read, Write},
    path::{Component, Path},
};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{db::Vault, error::Error, organization::fold};

const VERSION: u32 = 2;
const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Backup {
    version: u32,
    created_at: String,
    manifest: Manifest,
    metadata: Metadata,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Manifest {
    vault_id: String,
    vault_name: String,
    includes_source_files: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Metadata {
    topics: Vec<Topic>,
    tags: Vec<Named>,
    collections: Vec<Named>,
    series: Vec<Named>,
    articles: Vec<Article>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    id: String,
    name: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Topic {
    id: String,
    name: String,
    parent: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Article {
    id: String,
    path: String,
    source_key: Option<String>,
    content_hash: Option<String>,
    reading: Option<Reading>,
    topic: Option<String>,
    tags: Vec<String>,
    collections: Vec<Collection>,
    series: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    annotations: Vec<crate::annotations::Saved>,
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reading {
    status: String,
    progress: f64,
    anchor: Option<String>,
    last_opened: Option<String>,
    completed_at: Option<String>,
    favorite: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Collection {
    id: String,
    position: u64,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    id: String,
    number: i32,
    supplemental: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    vault_name: String,
    articles: usize,
    organizers: usize,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub token: String,
    pub summary: Summary,
    pub matched: usize,
    pub unmatched: usize,
    pub with_existing_metadata: usize,
}

pub struct Plan {
    pub preview: Preview,
    matches: Vec<Option<String>>,
    fingerprint: Vec<u8>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    KeepExisting,
    RestoreSaved,
}

fn problem(message: &'static str) -> Error {
    Error::Maintenance(message)
}

impl Backup {
    pub fn summary(&self) -> Summary {
        let metadata = &self.metadata;
        Summary {
            vault_name: self.manifest.vault_name.clone(),
            articles: metadata.articles.len(),
            organizers: metadata.topics.len()
                + metadata.tags.len()
                + metadata.collections.len()
                + metadata.series.len(),
        }
    }
}

// Every table is read from the same SQLite read transaction, including data in the WAL.
pub fn capture(db: &mut Connection, vault: &Vault) -> Result<Backup, Error> {
    let tx = db.transaction()?;
    let result = Backup {
        version: VERSION,
        created_at: tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", [], |row| {
            row.get(0)
        })?,
        manifest: Manifest {
            vault_id: vault.id.clone(),
            vault_name: vault.name.clone(),
            includes_source_files: false,
        },
        metadata: metadata(&tx)?,
    };
    tx.commit()?;
    Ok(result)
}

fn metadata(db: &Connection) -> Result<Metadata, Error> {
    let names = |table: &'static str| -> Result<Vec<Named>, Error> {
        let mut statement = db.prepare(&format!("SELECT id, name FROM {table} ORDER BY id"))?;
        let rows = statement.query_map([], |row| {
            Ok(Named {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    };
    let topics = {
        let mut q = db.prepare("SELECT id, name, parent_id FROM topics ORDER BY id")?;
        let rows = q.query_map([], |row| {
            Ok(Topic {
                id: row.get(0)?,
                name: row.get(1)?,
                parent: row.get(2)?,
            })
        })?;
        rows.collect::<Result<_, _>>()?
    };
    let mut query = db.prepare(
        "SELECT a.id, a.relative_path, a.source_key, a.content_hash, t.topic_id,
            r.status, r.progress, r.anchor_json, r.last_opened_at, r.completed_at, r.favorite,
            (SELECT json_group_array(tag_id) FROM (SELECT tag_id FROM article_tags x WHERE x.article_id = a.id ORDER BY tag_id)),
            (SELECT json_group_array(json_object('id', collection_id, 'position', position))
             FROM (SELECT collection_id, position FROM collection_members c WHERE c.article_id = a.id ORDER BY collection_id)),
            (SELECT json_group_array(json_object('id', series_id, 'number', part, 'supplemental', json(CASE supplemental WHEN 1 THEN 'true' ELSE 'false' END)))
             FROM (SELECT series_id, part, supplemental FROM series_members s WHERE s.article_id = a.id ORDER BY series_id))
         FROM articles a LEFT JOIN reading_state r ON r.article_id = a.id
         LEFT JOIN article_topics t ON t.article_id = a.id
         WHERE r.article_id IS NOT NULL OR t.article_id IS NOT NULL
            OR EXISTS (SELECT 1 FROM article_tags WHERE article_id = a.id)
            OR EXISTS (SELECT 1 FROM collection_members WHERE article_id = a.id)
            OR EXISTS (SELECT 1 FROM series_members WHERE article_id = a.id)
            OR EXISTS (SELECT 1 FROM annotations WHERE article_id = a.id)
         ORDER BY a.id",
    )?;
    let mut rows = query.query([])?;
    let mut articles = Vec::new();
    while let Some(row) = rows.next()? {
        let reading = if let Some(status) = row.get::<_, Option<String>>(5)? {
            Some(Reading {
                status,
                progress: row.get(6)?,
                anchor: row.get(7)?,
                last_opened: row.get(8)?,
                completed_at: row.get(9)?,
                favorite: row.get(10)?,
            })
        } else {
            None
        };
        let id: String = row.get(0)?;
        articles.push(Article {
            annotations: crate::annotations::for_backup(db, &id)?,
            id,
            path: row.get(1)?,
            source_key: row.get(2)?,
            content_hash: row.get(3)?,
            topic: row.get(4)?,
            reading,
            tags: parse(&row.get::<_, String>(11)?)?,
            collections: parse(&row.get::<_, String>(12)?)?,
            series: parse(&row.get::<_, String>(13)?)?,
        });
    }
    Ok(Metadata {
        topics,
        tags: names("tags")?,
        collections: names("collections")?,
        series: names("series")?,
        articles,
    })
}

fn parse<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, Error> {
    serde_json::from_str(json)
        .map_err(|_| problem("The metadata backup is invalid or uses an unsupported format."))
}

pub fn write(path: &Path, backup: &Backup) -> Result<(), Error> {
    let parent = path.parent().ok_or(Error::InvalidPath)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let data = serde_json::to_vec(backup)
        .map_err(|_| problem("Folio could not encode the metadata backup."))?;
    if data.len() as u64 > MAX_BYTES {
        return Err(problem("The metadata backup exceeds the 64 MiB limit."));
    }
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path).map_err(|error| {
        if error.error.kind() == std::io::ErrorKind::AlreadyExists {
            problem("A file with that name already exists. Choose a new backup filename.")
        } else {
            error.error.into()
        }
    })?;
    Ok(())
}

pub fn read(path: &Path) -> Result<Backup, Error> {
    if !path.metadata()?.is_file() {
        return Err(problem("Choose a regular Folio backup file."));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(problem("The metadata backup exceeds the 64 MiB limit."));
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|_| problem("The metadata backup must be UTF-8."))?;
    let backup: Backup = parse(text)?;
    validate(&backup)?;
    Ok(backup)
}

fn validate(backup: &Backup) -> Result<(), Error> {
    let invalid = || problem("The backup contains invalid or inconsistent vault metadata.");
    let data = &backup.metadata;
    if !matches!(backup.version, 1 | VERSION) || backup.manifest.includes_source_files {
        return Err(problem("This Folio backup version is unsupported."));
    }
    if Uuid::parse_str(&backup.manifest.vault_id).is_err()
        || backup.manifest.vault_name.len() > 2048
        || backup.created_at.len() > 64
        || data.articles.len() > 100_000
    {
        return Err(invalid());
    }
    let check_names = |names: Vec<(&str, &str)>| -> Result<HashSet<String>, Error> {
        let mut ids = HashSet::new();
        for (id, name) in names {
            if Uuid::parse_str(id).is_err()
                || name.is_empty()
                || name.chars().count() > 100
                || name.chars().any(char::is_control)
                || !ids.insert(id.to_owned())
            {
                return Err(invalid());
            }
        }
        Ok(ids)
    };
    let topics = check_names(
        data.topics
            .iter()
            .map(|item| (item.id.as_str(), item.name.as_str()))
            .collect(),
    )?;
    let tags = check_names(
        data.tags
            .iter()
            .map(|item| (item.id.as_str(), item.name.as_str()))
            .collect(),
    )?;
    let collections = check_names(
        data.collections
            .iter()
            .map(|item| (item.id.as_str(), item.name.as_str()))
            .collect(),
    )?;
    let series = check_names(
        data.series
            .iter()
            .map(|item| (item.id.as_str(), item.name.as_str()))
            .collect(),
    )?;
    order_topics(&data.topics)?;
    let mut article_ids = HashSet::new();
    let mut paths = HashSet::new();
    let mut annotation_ids = HashSet::new();
    for article in &data.articles {
        let path = Path::new(&article.path);
        if Uuid::parse_str(&article.id).is_err()
            || !article_ids.insert(&article.id)
            || !paths.insert(&article.path)
            || article.path.len() > 16_384
            || article.path.contains('\0')
            || path.as_os_str().is_empty()
            || path
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
            || article
                .source_key
                .as_ref()
                .is_some_and(|value| value.len() > 256)
            || article
                .content_hash
                .as_ref()
                .is_some_and(|value| value.len() > 128)
            || article
                .topic
                .as_ref()
                .is_some_and(|id| !topics.contains(id))
            || article.tags.iter().any(|id| !tags.contains(id))
            || article.collections.iter().any(|member| {
                !collections.contains(&member.id) || member.position > i64::MAX as u64
            })
            || article.series.iter().any(|part| !series.contains(&part.id))
        {
            return Err(invalid());
        }
        if let Some(reading) = &article.reading {
            if !matches!(reading.status.as_str(), "unread" | "reading" | "completed")
                || !(0.0..=1.0).contains(&reading.progress)
                || reading
                    .last_opened
                    .as_ref()
                    .is_some_and(|value| value.len() > 64)
                || reading
                    .completed_at
                    .as_ref()
                    .is_some_and(|value| value.len() > 64)
                || reading
                    .anchor
                    .as_ref()
                    .is_some_and(|value| !crate::reader::valid_saved_anchor(value))
            {
                return Err(invalid());
            }
        }
        if article.annotations.len() > crate::annotations::PER_ARTICLE
            || (backup.version == 1 && !article.annotations.is_empty())
            || article
                .annotations
                .iter()
                .any(|item| !item.valid() || !annotation_ids.insert(item.id()))
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn order_topics(topics: &[Topic]) -> Result<Vec<&Topic>, Error> {
    let by_id: HashMap<_, _> = topics.iter().map(|item| (item.id.as_str(), item)).collect();
    let mut ordered = Vec::with_capacity(topics.len());
    let mut visited = HashSet::new();
    for topic in topics {
        let mut chain = Vec::new();
        let mut current = Some(topic.id.as_str());
        while let Some(id) = current {
            if visited.contains(id) {
                break;
            }
            if chain.len() == 512 || chain.iter().any(|item: &&Topic| item.id == id) {
                return Err(problem(
                    "The backup topic hierarchy is too deep or contains a cycle.",
                ));
            }
            let Some(item) = by_id.get(id) else {
                return Err(problem("The backup refers to a missing parent topic."));
            };
            current = item.parent.as_deref();
            chain.push(*item);
        }
        for item in chain.into_iter().rev() {
            visited.insert(item.id.as_str());
            ordered.push(item);
        }
    }
    Ok(ordered)
}

fn matching_articles(
    db: &Connection,
    backup: &Backup,
    same_vault: bool,
) -> Result<Vec<Option<String>>, Error> {
    let mut claimed = HashSet::new();
    let mut matches = Vec::with_capacity(backup.metadata.articles.len());
    // Reserve exact matches first so an earlier fallback cannot claim a later article's ID.
    for article in &backup.metadata.articles {
        let exact = db.query_row(
            "SELECT id FROM articles WHERE (?1 AND id = ?2) OR (relative_path = ?3 AND content_hash = ?4)
             ORDER BY CASE WHEN ?1 AND id = ?2 THEN 0 ELSE 1 END LIMIT 1",
            params![same_vault, article.id, article.path, article.content_hash], |row| row.get::<_, String>(0),
        ).optional()?;
        matches.push(exact.filter(|id| claimed.insert(id.clone())));
    }
    let mut by_hash =
        db.prepare("SELECT id FROM articles WHERE available = 1 AND content_hash = ?1 LIMIT 2")?;
    let mut by_source =
        db.prepare("SELECT id FROM articles WHERE available = 1 AND source_key = ?1 LIMIT 2")?;
    for (article, matched) in backup.metadata.articles.iter().zip(&mut matches) {
        if matched.is_some() {
            continue;
        }
        let mut candidates = by_hash
            .query_map([&article.content_hash], |row| row.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        if candidates.is_empty() {
            candidates = by_source
                .query_map([&article.source_key], |row| row.get(0))?
                .collect::<Result<Vec<String>, _>>()?;
        }
        if candidates.len() == 1 {
            *matched = candidates
                .into_iter()
                .next()
                .filter(|id| claimed.insert(id.clone()));
        }
    }
    Ok(matches)
}

fn fingerprint(metadata: &Metadata) -> Result<Vec<u8>, Error> {
    let payload = serde_json::to_vec(metadata)
        .map_err(|_| problem("Folio could not check the current metadata."))?;
    Ok(Sha256::digest(payload).to_vec())
}

fn plan(db: &Connection, vault: &Vault, backup: &Backup, token: String) -> Result<Plan, Error> {
    let current = metadata(db)?;
    let existing: HashSet<_> = current.articles.iter().map(|article| &article.id).collect();
    let matches = matching_articles(db, backup, vault.id == backup.manifest.vault_id)?;
    let matched = matches.iter().flatten().count();
    let with_existing_metadata = matches
        .iter()
        .flatten()
        .filter(|id| existing.contains(id))
        .count();
    Ok(Plan {
        preview: Preview {
            token,
            summary: backup.summary(),
            matched,
            unmatched: matches.len() - matched,
            with_existing_metadata,
        },
        matches,
        fingerprint: fingerprint(&current)?,
    })
}

pub fn preview(db: &mut Connection, vault: &Vault, backup: &Backup) -> Result<Plan, Error> {
    let tx = db.transaction()?;
    let result = plan(&tx, vault, backup, Uuid::new_v4().to_string())?;
    tx.commit()?;
    Ok(result)
}

pub fn restore(
    db: &mut Connection,
    vault: &Vault,
    backup: &Backup,
    saved: &Plan,
    policy: ConflictPolicy,
) -> Result<usize, Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = plan(&tx, vault, backup, saved.preview.token.clone())?;
    if current.matches != saved.matches || current.fingerprint != saved.fingerprint {
        return Err(problem(
            "The library changed since the preview. Preview the backup again before restoring.",
        ));
    }
    let same_vault = vault.id == backup.manifest.vault_id;
    let data = &backup.metadata;
    let mut topics = HashMap::new();
    for topic in order_topics(&data.topics)? {
        let parent = topic.parent.as_ref().map(|id| &topics[id]);
        let existing = tx.query_row(
            "SELECT id FROM topics WHERE (?1 AND id = ?2) OR (parent_id IS ?3 AND normalized_name = ?4)
             ORDER BY CASE WHEN ?1 AND id = ?2 THEN 0 ELSE 1 END LIMIT 1",
            params![same_vault, topic.id, parent, fold(&topic.name)], |row| row.get::<_, String>(0),
        ).optional()?;
        let id = if let Some(id) = existing {
            id
        } else {
            let id = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO topics(id, name, parent_id, normalized_name) VALUES (?1, ?2, ?3, ?4)",
                params![id, topic.name, parent, fold(&topic.name)],
            )?;
            id
        };
        topics.insert(topic.id.clone(), id);
    }
    let tags = restore_names(&tx, "tags", &data.tags, same_vault)?;
    let collections = restore_names(&tx, "collections", &data.collections, same_vault)?;
    let series = restore_names(&tx, "series", &data.series, same_vault)?;
    let replace = matches!(policy, ConflictPolicy::RestoreSaved);
    let mut to_add = Vec::new();
    for (article, matched) in data.articles.iter().zip(&current.matches) {
        let Some(id) = matched else { continue };
        if let Some(reading) = &article.reading {
            tx.execute(
                "INSERT INTO reading_state(article_id, status, progress, anchor_json, last_opened_at, completed_at, favorite)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(article_id) DO UPDATE SET status = excluded.status, progress = excluded.progress,
                 anchor_json = excluded.anchor_json, last_opened_at = coalesce(excluded.last_opened_at, reading_state.last_opened_at),
                 completed_at = excluded.completed_at, favorite = excluded.favorite
                 WHERE ?8 OR (reading_state.status = 'unread' AND reading_state.progress = 0 AND reading_state.anchor_json IS NULL AND reading_state.favorite = 0)",
                params![id, reading.status, reading.progress, reading.anchor, reading.last_opened, reading.completed_at, reading.favorite, replace],
            )?;
        }
        if let Some(topic) = &article.topic {
            tx.execute(
                "INSERT INTO article_topics(article_id, topic_id) VALUES (?1, ?2)
                 ON CONFLICT(article_id) DO UPDATE SET topic_id = excluded.topic_id WHERE ?3",
                params![id, topics[topic], replace],
            )?;
        }
        for tag in &article.tags {
            tx.execute(
                "INSERT OR IGNORE INTO article_tags(article_id, tag_id) VALUES (?1, ?2)",
                params![id, tags[tag]],
            )?;
        }
        for member in &article.collections {
            to_add.push((&collections[&member.id], member.position, id));
        }
        for part in &article.series {
            tx.execute(
                "INSERT INTO series_members(series_id, article_id, part, supplemental) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(series_id, article_id) DO UPDATE SET part = excluded.part, supplemental = excluded.supplemental WHERE ?5",
                params![series[&part.id], id, part.number, part.supplemental, replace],
            )?;
        }
        for annotation in &article.annotations {
            annotation.restore(&tx, id)?;
        }
    }
    to_add.sort_unstable();
    for (collection, _, article) in to_add {
        tx.execute(
            "INSERT OR IGNORE INTO collection_members(collection_id, article_id, position)
             SELECT ?1, ?2, coalesce(max(position), 0) + 1 FROM collection_members WHERE collection_id = ?1",
            params![collection, article],
        )?;
    }
    tx.commit()?;
    Ok(current.preview.matched)
}

fn restore_names(
    db: &Connection,
    table: &'static str,
    entries: &[Named],
    same_vault: bool,
) -> Result<HashMap<String, String>, Error> {
    let find = format!(
        "SELECT id FROM {table} WHERE (?1 AND id = ?2) OR normalized_name = ?3
        ORDER BY CASE WHEN ?1 AND id = ?2 THEN 0 ELSE 1 END LIMIT 1"
    );
    let insert = format!("INSERT INTO {table}(id, name, normalized_name) VALUES (?1, ?2, ?3)");
    let mut mapped = HashMap::new();
    for item in entries {
        let name = fold(&item.name);
        let existing = db
            .query_row(&find, params![same_vault, item.id, name], |row| {
                row.get::<_, String>(0)
            })
            .optional()?;
        let id = match existing {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4().to_string();
                db.execute(&insert, params![id, item.name, name])?;
                id
            }
        };
        mapped.insert(item.id.clone(), id);
    }
    Ok(mapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Repository,
        library::reconcile,
        organization::{self, Change, Group},
    };
    use std::fs;

    #[test]
    fn exports_a_consistent_snapshot_and_restores_it_in_a_fresh_install() {
        let storage = tempfile::tempdir().unwrap();
        let vault_folder = tempfile::tempdir().unwrap();
        let path = vault_folder.path().join("note.md");
        let article = "# Networking\n\nAn article with local metadata.";
        fs::write(&path, article).unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(vault_folder.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let id: String = db
            .query_row("SELECT id FROM articles", [], |row| row.get(0))
            .unwrap();
        let topic = organization::apply(
            &mut db,
            Change::SaveTopic {
                id: None,
                name: "Engineering".into(),
                parent_id: None,
            },
        )
        .unwrap()
        .unwrap();
        let child = organization::apply(
            &mut db,
            Change::SaveTopic {
                id: None,
                name: "Networking".into(),
                parent_id: Some(topic),
            },
        )
        .unwrap()
        .unwrap();
        let tag = organization::apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Tag,
                id: None,
                name: "Infra".into(),
            },
        )
        .unwrap()
        .unwrap();
        let collection = organization::apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Collection,
                id: None,
                name: "Queue".into(),
            },
        )
        .unwrap()
        .unwrap();
        let series = organization::apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Series,
                id: None,
                name: "Basics".into(),
            },
        )
        .unwrap()
        .unwrap();
        for change in [
            Change::AssignTopic {
                article_id: id.clone(),
                topic_id: Some(child),
            },
            Change::AssignTag {
                article_id: id.clone(),
                tag_id: tag,
                included: true,
            },
            Change::AssignCollection {
                article_id: id.clone(),
                collection_id: collection,
                included: true,
            },
            Change::AssignSeries {
                article_id: id.clone(),
                series_id: series,
                part: Some(3),
                supplemental: true,
            },
            Change::ToggleFavorite {
                article_id: id.clone(),
            },
        ] {
            organization::apply(&mut db, change).unwrap();
        }
        db.execute(
            "UPDATE reading_state SET progress = .65, status = 'reading' WHERE article_id = ?1",
            [&id],
        )
        .unwrap();
        let output = storage.path().join("Folio-backup.json");
        write(&output, &capture(&mut db, &vault).unwrap()).unwrap();
        let bytes = fs::read(&output).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("An article with local metadata"));
        assert!(write(&output, &capture(&mut db, &vault).unwrap()).is_err());
        assert_eq!(fs::read(&output).unwrap(), bytes);

        let fresh_storage = tempfile::tempdir().unwrap();
        let mut fresh_repo = Repository::open(fresh_storage.path()).unwrap();
        let fresh = fresh_repo.select(vault_folder.path(), false).unwrap();
        let mut fresh_db = fresh_repo.library(&fresh.id).unwrap();
        reconcile(&mut fresh_db, &fresh.path, || false, |_| {}).unwrap();
        let snapshot = read(&output).unwrap();
        let new_id: String = fresh_db
            .query_row("SELECT id FROM articles", [], |row| row.get(0))
            .unwrap();
        assert_ne!(new_id, id);
        let preview = preview(&mut fresh_db, &fresh, &snapshot).unwrap();
        assert_eq!(preview.preview.matched, 1);
        restore(
            &mut fresh_db,
            &fresh,
            &snapshot,
            &preview,
            ConflictPolicy::KeepExisting,
        )
        .unwrap();
        drop(fresh_db);
        let mut db = fresh_repo.library(&fresh.id).unwrap();
        let after = capture(&mut db, &fresh).unwrap();
        let restored = &after.metadata.articles[0];
        assert_eq!(restored.id, new_id);
        assert!(restored.reading.as_ref().unwrap().favorite);
        assert_eq!(restored.reading.as_ref().unwrap().progress, 0.65);
        assert!(restored.topic.is_some());
        assert_eq!(restored.tags.len(), 1);
        assert_eq!(restored.collections.len(), 1);
        assert_eq!(restored.series[0].number, 3);
        assert!(restored.series[0].supplemental);
        assert_eq!(fs::read_to_string(path).unwrap(), article);
    }

    #[test]
    fn refuses_changed_previews_and_keeps_newer_state_by_default() {
        let storage = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(source.path(), false).unwrap();
        fs::write(vault.path.join("note.md"), "# Note").unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        db.execute("INSERT INTO reading_state(article_id, status, progress) SELECT id, 'reading', .3 FROM articles", []).unwrap();
        let backup = capture(&mut db, &vault).unwrap();
        let old = preview(&mut db, &vault, &backup).unwrap();
        db.execute("UPDATE reading_state SET progress = .8", [])
            .unwrap();
        assert!(restore(&mut db, &vault, &backup, &old, ConflictPolicy::RestoreSaved).is_err());
        let current = preview(&mut db, &vault, &backup).unwrap();
        restore(
            &mut db,
            &vault,
            &backup,
            &current,
            ConflictPolicy::KeepExisting,
        )
        .unwrap();
        let progress = |db: &Connection| {
            db.query_row("SELECT progress FROM reading_state", [], |row| {
                row.get::<_, f64>(0)
            })
            .unwrap()
        };
        assert_eq!(progress(&db), 0.8);
        let current = preview(&mut db, &vault, &backup).unwrap();
        restore(
            &mut db,
            &vault,
            &backup,
            &current,
            ConflictPolicy::RestoreSaved,
        )
        .unwrap();
        assert_eq!(progress(&db), 0.3);
        let broken = storage.path().join("corrupt.json");
        fs::write(&broken, "{\"version\":1").unwrap();
        assert!(read(&broken).is_err());
    }

    #[test]
    fn a_full_database_rolls_back_the_entire_restore() {
        let storage = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(source.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        let mut backup = capture(&mut db, &vault).unwrap();
        backup.metadata.tags = (0..2_000)
            .map(|index| Named {
                id: Uuid::new_v4().to_string(),
                name: format!("Tag {index} with enough text to require additional SQLite pages"),
            })
            .collect();
        let plan = preview(&mut db, &vault, &backup).unwrap();
        let limit: u32 = db
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .unwrap();
        db.pragma_update(None, "max_page_count", limit).unwrap();
        let result = restore(
            &mut db,
            &vault,
            &backup,
            &plan,
            ConflictPolicy::KeepExisting,
        );
        assert!(
            matches!(result, Err(Error::Database(ref error)) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull))
        );
        let tags: u32 = db
            .query_row("SELECT count(*) FROM tags", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tags, 0);
    }
}
