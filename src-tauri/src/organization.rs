use std::{collections::HashMap, sync::OnceLock};

use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use unicode_casefold::UnicodeCaseFold;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::error::Error;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Group {
    Tag,
    Collection,
    Series,
}

impl Group {
    fn table(self) -> &'static str {
        match self {
            Self::Tag => "tags",
            Self::Collection => "collections",
            Self::Series => "series",
        }
    }
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Unread,
    Reading,
    Completed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Reading => "reading",
            Self::Completed => "completed",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    id: String,
    name: String,
    count: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    id: String,
    name: String,
    parent_id: Option<String>,
    count: u64,
}
#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    name: String,
    part: i32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedArticle {
    article_id: String,
    title: String,
    suggestion: Suggestion,
}
#[derive(Serialize)]
pub struct Overview {
    topics: Vec<Topic>,
    tags: Vec<Named>,
    collections: Vec<Named>,
    series: Vec<Named>,
    suggestions: Vec<SuggestedArticle>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    series_id: String,
    name: String,
    part: i32,
    supplemental: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArticleOrganization {
    topic_id: Option<String>,
    tag_ids: Vec<String>,
    collection_ids: Vec<String>,
    series: Vec<Membership>,
    favorite: bool,
    status: String,
    suggestion: Option<Suggestion>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesPart {
    article_id: String,
    title: String,
    part: i32,
    supplemental: bool,
    status: String,
    duplicate: bool,
}
#[derive(Serialize)]
pub struct Gap {
    start: i32,
    end: i32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesDetails {
    name: String,
    parts: Vec<SeriesPart>,
    gaps: Vec<Gap>,
    gap_count: u64,
    completed: usize,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Up,
    Down,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Change {
    SaveTopic {
        id: Option<String>,
        name: String,
        parent_id: Option<String>,
    },
    SaveGroup {
        group: Group,
        id: Option<String>,
        name: String,
    },
    RemoveTag {
        id: String,
    },
    MergeTags {
        from: String,
        into: String,
    },
    AssignTopic {
        article_id: String,
        topic_id: Option<String>,
    },
    AssignTag {
        article_id: String,
        tag_id: String,
        included: bool,
    },
    AssignCollection {
        article_id: String,
        collection_id: String,
        included: bool,
    },
    MoveCollection {
        article_id: String,
        collection_id: String,
        direction: Direction,
    },
    AssignSeries {
        article_id: String,
        series_id: String,
        part: Option<i32>,
        supplemental: bool,
    },
    ConfirmSuggestion {
        article_id: String,
    },
    SetStatus {
        article_id: String,
        status: Status,
    },
    ToggleFavorite {
        article_id: String,
    },
}

pub fn fold(text: &str) -> String {
    text.nfkc().case_fold().nfkc().collect()
}

fn normalized_name(value: &str) -> Result<(String, String), Error> {
    let name = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(Error::Organization(
            "Enter a name between 1 and 100 characters.",
        ));
    }
    let normalized = fold(&name);
    Ok((name, normalized))
}

pub fn detect_series(title: &str) -> Option<Suggestion> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"(?i)^(.+?)(?:\s*[:–—-]\s*|\s+)(?:part\s*#?\s*|#\s*)(\d{1,10})\s*$")
            .expect("fixed series pattern")
    });
    let captures = pattern.captures(title)?;
    let (name, _) = normalized_name(
        captures
            .get(1)?
            .as_str()
            .trim_end_matches([' ', ':', '-', '—', '–']),
    )
    .ok()?;
    let part = captures.get(2)?.as_str().parse().ok()?;
    Some(Suggestion { name, part })
}

pub fn overview(db: &Connection) -> Result<Overview, Error> {
    let mut query = db.prepare(
        "WITH RECURSIVE descendants(scope, member) AS (
             SELECT id, id FROM topics
             UNION ALL SELECT d.scope, t.id FROM descendants d JOIN topics t ON t.parent_id = d.member
         ), counts AS (
             SELECT d.scope, count(*) AS total FROM descendants d
             JOIN article_topics at ON at.topic_id = d.member
             JOIN articles a ON a.id = at.article_id AND a.available = 1 GROUP BY d.scope
         )
         SELECT t.id, t.name, t.parent_id, coalesce(c.total, 0) FROM topics t
         LEFT JOIN counts c ON c.scope = t.id ORDER BY t.normalized_name, t.id",
    )?;
    let topics = query
        .query_map([], |row| {
            Ok(Topic {
                id: row.get(0)?,
                name: row.get(1)?,
                parent_id: row.get(2)?,
                count: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Overview {
        topics,
        tags: names(db, Group::Tag)?,
        collections: names(db, Group::Collection)?,
        series: names(db, Group::Series)?,
        suggestions: suggestions(db)?,
    })
}

fn names(db: &Connection, group: Group) -> Result<Vec<Named>, Error> {
    let (members, column) = match group {
        Group::Tag => ("article_tags", "tag_id"),
        Group::Collection => ("collection_members", "collection_id"),
        Group::Series => ("series_members", "series_id"),
    };
    let sql = format!(
        "SELECT n.id, n.name, count(a.id) FROM {} n LEFT JOIN {members} m ON m.{column} = n.id
         LEFT JOIN articles a ON a.id = m.article_id AND a.available = 1 GROUP BY n.id ORDER BY n.normalized_name, n.id",
        group.table(),
    );
    let mut statement = db.prepare(&sql)?;
    let rows = statement.query_map([], |row| {
        Ok(Named {
            id: row.get(0)?,
            name: row.get(1)?,
            count: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn suggestions(db: &Connection) -> Result<Vec<SuggestedArticle>, Error> {
    let mut query = db.prepare(
        "SELECT a.id, a.title FROM articles a WHERE a.available = 1
         AND (instr(a.title, '#') > 0 OR instr(lower(a.title), 'part ') > 0)
         AND NOT EXISTS (SELECT 1 FROM series_members s WHERE s.article_id = a.id)
         ORDER BY a.imported_at DESC, a.row_id DESC",
    )?;
    let mut rows = query.query([])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let title: String = row.get(1)?;
        let Some(suggestion) = detect_series(&title) else {
            continue;
        };
        result.push(SuggestedArticle {
            article_id: row.get(0)?,
            title,
            suggestion,
        });
        if result.len() == 60 {
            break;
        }
    }
    Ok(result)
}

pub fn article_organization(db: &Connection, id: &str) -> Result<ArticleOrganization, Error> {
    let (topic_id, status, favorite, title) = db
        .query_row(
            "SELECT at.topic_id, coalesce(r.status, 'unread'), coalesce(r.favorite, 0), a.title
         FROM articles a LEFT JOIN article_topics at ON at.article_id = a.id
         LEFT JOIN reading_state r ON r.article_id = a.id WHERE a.id = ?1 AND a.available = 1",
            [id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?
        .ok_or(Error::ArticleUnavailable)?;
    let ids = |sql: &str| -> Result<Vec<String>, Error> {
        let mut statement = db.prepare(sql)?;
        let rows = statement.query_map([id], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    };
    let tag_ids = ids("SELECT tag_id FROM article_tags WHERE article_id = ?1")?;
    let collection_ids = ids("SELECT collection_id FROM collection_members WHERE article_id = ?1")?;
    let mut statement = db.prepare(
        "SELECT s.id, s.name, m.part, m.supplemental FROM series_members m JOIN series s ON s.id = m.series_id
         WHERE m.article_id = ?1 ORDER BY s.normalized_name, s.id",
    )?;
    let series: Vec<_> = statement
        .query_map([id], |row| {
            Ok(Membership {
                series_id: row.get(0)?,
                name: row.get(1)?,
                part: row.get(2)?,
                supplemental: row.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let suggestion = if series.is_empty() {
        detect_series(&title)
    } else {
        None
    };
    Ok(ArticleOrganization {
        topic_id,
        tag_ids,
        collection_ids,
        series,
        favorite,
        status,
        suggestion,
    })
}

pub fn series_details(db: &Connection, id: &str) -> Result<SeriesDetails, Error> {
    let name = db
        .query_row("SELECT name FROM series WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?
        .ok_or(Error::Organization("This series no longer exists."))?;
    let mut query = db.prepare(
        "SELECT a.id, a.title, m.part, m.supplemental, coalesce(r.status, 'unread')
         FROM series_members m JOIN articles a ON a.id = m.article_id
         LEFT JOIN reading_state r ON r.article_id = a.id WHERE m.series_id = ?1 AND a.available = 1
         ORDER BY m.part, m.supplemental, a.title COLLATE NOCASE, a.row_id",
    )?;
    let mut parts = query
        .query_map([id], |row| {
            Ok(SeriesPart {
                article_id: row.get(0)?,
                title: row.get(1)?,
                part: row.get(2)?,
                supplemental: row.get(3)?,
                status: row.get(4)?,
                duplicate: false,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut counts = HashMap::new();
    let mut gaps = Vec::new();
    let mut gap_count = 0;
    let mut previous: Option<i32> = None;
    for entry in &parts {
        *counts.entry(entry.part).or_insert(0_usize) += 1;
        if let Some(previous) = previous {
            let gap = i64::from(entry.part) - i64::from(previous) - 1;
            if gap > 0 {
                gaps.push(Gap {
                    start: previous + 1,
                    end: entry.part - 1,
                });
                gap_count += gap as u64;
            }
        }
        previous = Some(entry.part);
    }
    let mut completed = 0;
    for entry in &mut parts {
        entry.duplicate = counts[&entry.part] > 1;
        completed += usize::from(entry.status == Status::Completed.as_str());
    }
    Ok(SeriesDetails {
        name,
        parts,
        gaps,
        gap_count,
        completed,
    })
}

fn known(db: &Connection, table: &'static str, id: &str) -> Result<(), Error> {
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = ?1)");
    if db.query_row(&sql, [id], |row| row.get::<_, bool>(0))? {
        Ok(())
    } else {
        Err(Error::Organization("That organizer no longer exists."))
    }
}

fn article_title(db: &Connection, id: &str) -> Result<String, Error> {
    db.query_row(
        "SELECT title FROM articles WHERE id = ?1 AND available = 1",
        [id],
        |row| row.get(0),
    )
    .optional()?
    .ok_or(Error::ArticleUnavailable)
}

fn save_topic(
    db: &Connection,
    id: Option<String>,
    name: &str,
    parent: Option<&str>,
) -> Result<String, Error> {
    let (name, normalized) = normalized_name(name)?;
    if let Some(id) = id.as_deref() {
        known(db, "topics", id)?;
    }
    if let Some(parent) = parent {
        known(db, "topics", parent)?;
    }
    let id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let cyclic = db.query_row(
        "WITH RECURSIVE lineage(id, parent_id) AS (
           SELECT id, parent_id FROM topics WHERE id = ?1
           UNION ALL SELECT t.id, t.parent_id FROM topics t JOIN lineage l ON t.id = l.parent_id
         ) SELECT EXISTS(SELECT 1 FROM lineage WHERE id = ?2)",
        params![parent, id],
        |row| row.get::<_, bool>(0),
    )?;
    if cyclic {
        return Err(Error::Organization(
            "A topic can’t be nested inside itself or one of its descendants.",
        ));
    }
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM topics WHERE parent_id IS ?1 AND normalized_name = ?2 AND id <> ?3)",
        params![parent, normalized, id], |row| row.get::<_, bool>(0),
    )? {
        return Err(Error::Organization("A topic with that name already exists at this level."));
    }
    db.execute(
        "INSERT INTO topics(id, name, normalized_name, parent_id) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, normalized_name = excluded.normalized_name, parent_id = excluded.parent_id",
        params![id, name, normalized, parent],
    )?;
    Ok(id)
}

fn save_group(
    db: &Connection,
    group: Group,
    id: Option<String>,
    name: &str,
) -> Result<String, Error> {
    let (name, normalized) = normalized_name(name)?;
    let table = group.table();
    if let Some(id) = id.as_deref() {
        known(db, table, id)?;
    }
    let id = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let exists = db.query_row(
        &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE normalized_name = ?1 AND id <> ?2)"),
        params![normalized, id],
        |row| row.get::<_, bool>(0),
    )?;
    if exists {
        return Err(Error::Organization("That name is already in use."));
    }
    db.execute(
        &format!("INSERT INTO {table}(id, name, normalized_name) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, normalized_name = excluded.normalized_name"),
        params![id, name, normalized],
    )?;
    Ok(id)
}

pub fn apply(db: &mut Connection, change: Change) -> Result<Option<String>, Error> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = match change {
        Change::SaveTopic {
            id,
            name,
            parent_id,
        } => Some(save_topic(&tx, id, &name, parent_id.as_deref())?),
        Change::SaveGroup { group, id, name } => Some(save_group(&tx, group, id, &name)?),
        other => {
            apply_membership(&tx, other)?;
            None
        }
    };
    tx.commit()?;
    Ok(id)
}

fn apply_membership(db: &Connection, change: Change) -> Result<(), Error> {
    match change {
        Change::AssignTopic {
            article_id,
            topic_id,
        } => {
            article_title(db, &article_id)?;
            if let Some(topic_id) = topic_id {
                known(db, "topics", &topic_id)?;
                db.execute(
                    "INSERT INTO article_topics(article_id, topic_id) VALUES (?1, ?2)
                     ON CONFLICT(article_id) DO UPDATE SET topic_id = excluded.topic_id",
                    params![article_id, topic_id],
                )?;
            } else {
                db.execute(
                    "DELETE FROM article_topics WHERE article_id = ?1",
                    [article_id],
                )?;
            }
        }
        Change::RemoveTag { id } => {
            db.execute("DELETE FROM tags WHERE id = ?1", [id])?;
        }
        Change::MergeTags { from, into } => {
            if from == into {
                return Err(Error::Organization("Choose a different tag to merge into."));
            }
            known(db, "tags", &from)?;
            known(db, "tags", &into)?;
            db.execute(
                "INSERT OR IGNORE INTO article_tags(article_id, tag_id) SELECT article_id, ?2 FROM article_tags WHERE tag_id = ?1",
                params![from, into],
            )?;
            db.execute("DELETE FROM tags WHERE id = ?1", [from])?;
        }
        Change::AssignTag {
            article_id,
            tag_id,
            included,
        } => {
            article_title(db, &article_id)?;
            known(db, "tags", &tag_id)?;
            let sql = if included {
                "INSERT OR IGNORE INTO article_tags(article_id, tag_id) VALUES (?1, ?2)"
            } else {
                "DELETE FROM article_tags WHERE article_id = ?1 AND tag_id = ?2"
            };
            db.execute(sql, params![article_id, tag_id])?;
        }
        Change::AssignCollection {
            article_id,
            collection_id,
            included,
        } => {
            article_title(db, &article_id)?;
            known(db, "collections", &collection_id)?;
            let sql = if included {
                "INSERT OR IGNORE INTO collection_members(article_id, collection_id, position)
                 SELECT ?1, ?2, coalesce(max(position), 0) + 1 FROM collection_members WHERE collection_id = ?2"
            } else {
                "DELETE FROM collection_members WHERE article_id = ?1 AND collection_id = ?2"
            };
            db.execute(sql, params![article_id, collection_id])?;
        }
        Change::MoveCollection {
            article_id,
            collection_id,
            direction,
        } => {
            move_collection(db, &article_id, &collection_id, direction)?;
        }
        Change::AssignSeries {
            article_id,
            series_id,
            part,
            supplemental,
        } => {
            article_title(db, &article_id)?;
            known(db, "series", &series_id)?;
            assign_series(db, &article_id, &series_id, part, supplemental)?;
        }
        Change::ConfirmSuggestion { article_id } => {
            let title = article_title(db, &article_id)?;
            let suggestion = detect_series(&title).ok_or(Error::Organization(
                "This title no longer matches a numbered series.",
            ))?;
            let name = fold(&suggestion.name);
            let existing: Option<String> = db
                .query_row(
                    "SELECT id FROM series WHERE normalized_name = ?1",
                    [name],
                    |row| row.get(0),
                )
                .optional()?;
            let id = match existing {
                Some(id) => id,
                None => save_group(db, Group::Series, None, &suggestion.name)?,
            };
            assign_series(db, &article_id, &id, Some(suggestion.part), false)?;
        }
        Change::SetStatus { article_id, status } => {
            article_title(db, &article_id)?;
            db.execute(
                "INSERT INTO reading_state(article_id, status, completed_at)
                 VALUES (?1, ?2, CASE WHEN ?2 = 'completed' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END)
                 ON CONFLICT(article_id) DO UPDATE SET status = excluded.status,
                 completed_at = CASE WHEN excluded.status = 'completed' THEN coalesce(reading_state.completed_at, excluded.completed_at) END",
                params![article_id, status.as_str()],
            )?;
        }
        Change::ToggleFavorite { article_id } => {
            article_title(db, &article_id)?;
            db.execute(
                "INSERT INTO reading_state(article_id, favorite) VALUES (?1, 1)
                 ON CONFLICT(article_id) DO UPDATE SET favorite = 1 - reading_state.favorite",
                [article_id],
            )?;
        }
        Change::SaveTopic { .. } | Change::SaveGroup { .. } => unreachable!("handled by apply"),
    }
    Ok(())
}

fn assign_series(
    db: &Connection,
    article: &str,
    series: &str,
    part: Option<i32>,
    supplemental: bool,
) -> Result<(), Error> {
    if let Some(part) = part {
        db.execute(
            "INSERT INTO series_members(article_id, series_id, part, supplemental) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(series_id, article_id) DO UPDATE SET part = excluded.part, supplemental = excluded.supplemental",
            params![article, series, part, supplemental],
        )?;
    } else {
        db.execute(
            "DELETE FROM series_members WHERE article_id = ?1 AND series_id = ?2",
            params![article, series],
        )?;
    }
    Ok(())
}

fn move_collection(
    db: &Connection,
    article: &str,
    collection: &str,
    direction: Direction,
) -> Result<(), Error> {
    let position: Option<i64> = db
        .query_row(
            "SELECT position FROM collection_members m JOIN articles a ON a.id = m.article_id
         WHERE m.collection_id = ?1 AND m.article_id = ?2 AND a.available = 1",
            params![collection, article],
            |row| row.get(0),
        )
        .optional()?;
    let Some(position) = position else {
        return Err(Error::Organization(
            "This article is no longer in the collection.",
        ));
    };
    let (comparison, order) = match direction {
        Direction::Up => ("<", "DESC"),
        Direction::Down => (">", "ASC"),
    };
    let sql = format!(
        "SELECT m.article_id, m.position FROM collection_members m JOIN articles a ON a.id = m.article_id
         WHERE m.collection_id = ?1 AND m.position {comparison} ?2 AND a.available = 1 ORDER BY m.position {order} LIMIT 1",
    );
    let adjacent: Option<(String, i64)> = db
        .query_row(&sql, params![collection, position], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    if let Some((other, other_position)) = adjacent {
        db.execute(
            "UPDATE collection_members SET position = CASE article_id WHEN ?2 THEN ?4 ELSE ?5 END
             WHERE collection_id = ?1 AND article_id IN (?2, ?3)",
            params![collection, article, other, other_position, position],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::Repository,
        library::{library_page, reconcile, LibraryFilter, Sort, View},
    };
    use std::fs;

    #[test]
    fn preserves_metadata_with_hierarchical_topics_tags_and_manual_collections() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(data.path()).unwrap();
        let vault = repo.select(root.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        fs::write(vault.path.join("a.md"), "# Alpha").unwrap();
        fs::write(vault.path.join("b.md"), "# Beta").unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let find = |db: &Connection, name| {
            db.query_row("SELECT id FROM articles WHERE title = ?1", [name], |row| {
                row.get::<_, String>(0)
            })
            .unwrap()
        };
        let alpha = find(&db, "Alpha");
        let beta = find(&db, "Beta");
        let root_id = apply(
            &mut db,
            Change::SaveTopic {
                id: None,
                name: "Systems".into(),
                parent_id: None,
            },
        )
        .unwrap()
        .unwrap();
        let child = apply(
            &mut db,
            Change::SaveTopic {
                id: None,
                name: "Storage".into(),
                parent_id: Some(root_id.clone()),
            },
        )
        .unwrap()
        .unwrap();
        assert!(apply(
            &mut db,
            Change::SaveTopic {
                id: Some(root_id.clone()),
                name: "Systems".into(),
                parent_id: Some(child.clone())
            }
        )
        .is_err());
        apply(
            &mut db,
            Change::AssignTopic {
                article_id: alpha.clone(),
                topic_id: Some(child),
            },
        )
        .unwrap();
        let tag = apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Tag,
                id: None,
                name: "  Straße ".into(),
            },
        )
        .unwrap()
        .unwrap();
        assert!(apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Tag,
                id: None,
                name: "STRASSE".into()
            }
        )
        .is_err());
        let other_tag = apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Tag,
                id: None,
                name: "Database".into(),
            },
        )
        .unwrap()
        .unwrap();
        apply(
            &mut db,
            Change::AssignTag {
                article_id: alpha.clone(),
                tag_id: tag.clone(),
                included: true,
            },
        )
        .unwrap();
        apply(
            &mut db,
            Change::AssignTag {
                article_id: alpha.clone(),
                tag_id: other_tag.clone(),
                included: true,
            },
        )
        .unwrap();
        apply(
            &mut db,
            Change::MergeTags {
                from: tag,
                into: other_tag.clone(),
            },
        )
        .unwrap();
        assert_eq!(
            article_organization(&db, &alpha).unwrap().tag_ids,
            vec![other_tag.clone()]
        );
        apply(
            &mut db,
            Change::SetStatus {
                article_id: alpha.clone(),
                status: Status::Reading,
            },
        )
        .unwrap();
        apply(
            &mut db,
            Change::ToggleFavorite {
                article_id: alpha.clone(),
            },
        )
        .unwrap();
        let subset = serde_json::from_value::<LibraryFilter>(
            serde_json::json!({ "scope": { "kind": "topic", "id": root_id }, "tagId": other_tag }),
        )
        .unwrap();
        let page = library_page(&db, View::Reading, Sort::Title, None, subset).unwrap();
        assert_eq!(page.articles.len(), 1);
        assert_eq!(page.counts, [1, 0, 1, 0, 1]);
        let collection = apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Collection,
                id: None,
                name: "Queue".into(),
            },
        )
        .unwrap()
        .unwrap();
        for article_id in [&alpha, &beta] {
            apply(
                &mut db,
                Change::AssignCollection {
                    article_id: article_id.clone(),
                    collection_id: collection.clone(),
                    included: true,
                },
            )
            .unwrap();
        }
        apply(
            &mut db,
            Change::MoveCollection {
                article_id: beta.clone(),
                collection_id: collection,
                direction: Direction::Up,
            },
        )
        .unwrap();
        let first: String = db
            .query_row(
                "SELECT article_id FROM collection_members ORDER BY position LIMIT 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(first, beta);
        apply(&mut db, Change::RemoveTag { id: other_tag }).unwrap();
        assert!(article_organization(&db, &alpha)
            .unwrap()
            .tag_ids
            .is_empty());
        assert!(vault.path.join("a.md").is_file());
    }

    #[test]
    fn confirms_numbered_series_and_identifies_only_internal_gaps() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(data.path()).unwrap();
        let vault = repo.select(root.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        for (file, title) in [
            ("first", "AWS Essentials - #7"),
            ("third", "AWS Essentials — #9"),
            ("fourth", "aws essentials: Part 10"),
            ("supplement", "Related notes"),
        ] {
            fs::write(
                vault.path.join(format!("{file}.md")),
                format!("# {title}\n"),
            )
            .unwrap();
        }
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let preview = overview(&db).unwrap().suggestions;
        assert_eq!(preview.len(), 3);
        for suggestion in preview {
            apply(
                &mut db,
                Change::ConfirmSuggestion {
                    article_id: suggestion.article_id,
                },
            )
            .unwrap();
        }
        let named = overview(&db).unwrap().series;
        assert_eq!(named.len(), 1);
        let id = &named[0].id;
        let before = series_details(&db, id).unwrap();
        assert_eq!(
            before
                .parts
                .iter()
                .map(|part| part.part)
                .collect::<Vec<_>>(),
            [7, 9, 10]
        );
        assert_eq!(before.gap_count, 1);
        assert_eq!((before.gaps[0].start, before.gaps[0].end), (8, 8));
        let id_supplement: String = db
            .query_row(
                "SELECT id FROM articles WHERE title = 'Related notes'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        apply(
            &mut db,
            Change::AssignSeries {
                article_id: id_supplement.clone(),
                series_id: id.clone(),
                part: Some(9),
                supplemental: true,
            },
        )
        .unwrap();
        apply(
            &mut db,
            Change::SetStatus {
                article_id: id_supplement,
                status: Status::Completed,
            },
        )
        .unwrap();
        let details = series_details(&db, id).unwrap();
        assert_eq!(details.completed, 1);
        assert_eq!(
            details.parts.iter().filter(|part| part.duplicate).count(),
            2
        );
        assert!(details.parts[2].supplemental);
        let filter = serde_json::from_value::<LibraryFilter>(
            serde_json::json!({ "scope": { "kind": "series", "id": id } }),
        )
        .unwrap();
        assert_eq!(
            library_page(&db, View::All, Sort::SeriesPosition, None, filter)
                .unwrap()
                .articles
                .len(),
            4
        );
    }
}
