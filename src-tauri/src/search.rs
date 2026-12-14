use rusqlite::{params_from_iter, types::Value, Connection};
use serde::Serialize;

use crate::{
    error::Error,
    organization::{fold, Status},
};

const PAGE_SIZE: usize = 25;
const HIT_START: char = '\u{001e}';
const HIT_END: char = '\u{001f}';

#[derive(Debug, PartialEq, Eq)]
enum Filter {
    Tag(String),
    Topic(String),
    Author(String),
    Status(Status),
    Series(String),
    Collection(String),
    HasImages,
}

#[derive(Debug)]
struct Query {
    terms: Vec<String>,
    filters: Vec<Filter>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snippet {
    text: String,
    hit: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    id: String,
    title: String,
    author: Option<String>,
    snippet: Vec<Snippet>,
}

#[derive(Serialize)]
pub struct SearchPage {
    pub hits: Vec<SearchHit>,
    pub next: Option<u32>,
}

fn message(text: impl Into<String>) -> Error {
    Error::Search(text.into())
}

fn parse(input: &str) -> Result<Query, Error> {
    if input.chars().count() > 400 {
        return Err(message("Search queries can contain up to 400 characters."));
    }
    let mut query = Query {
        terms: Vec::new(),
        filters: Vec::new(),
    };
    let mut text = input.chars().peekable();
    while let Some(character) = text.peek().copied() {
        if character.is_whitespace() {
            text.next();
            continue;
        }
        if query.terms.len() + query.filters.len() == 24 {
            return Err(message("Use up to 24 terms and filters in a search."));
        }
        if character == '"' {
            query.terms.push(value(&mut text)?);
            continue;
        }
        let mut word = String::new();
        while let Some(character) = text.peek().copied() {
            if character.is_whitespace() || matches!(character, ':' | '"') {
                break;
            }
            text.next();
            word.push(character);
        }
        match text.peek() {
            Some(':') => {
                text.next();
                let filter_value = value(&mut text)?;
                query.filters.push(parse_filter(&word, &filter_value)?);
            }
            Some('"') => return Err(message("Place a space before a quoted phrase.")),
            _ if !word.is_empty() => query.terms.push(word),
            _ => return Err(message("Enter a search term or a filter.")),
        }
    }
    Ok(query)
}

fn value(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<String, Error> {
    let mut value = String::new();
    if chars.peek() == Some(&'"') {
        chars.next();
        loop {
            match chars.next() {
                Some('"') => break,
                Some('\\') => match chars.next() {
                    Some(character @ ('"' | '\\')) => value.push(character),
                    Some(character) => {
                        value.push('\\');
                        value.push(character);
                    }
                    None => return Err(message("Close the quoted search phrase.")),
                },
                Some(character) => value.push(character),
                None => return Err(message("Close the quoted search phrase.")),
            }
        }
        if chars
            .peek()
            .is_some_and(|character| !character.is_whitespace())
        {
            return Err(message("Place a space after a quoted value."));
        }
    } else {
        while let Some(character) = chars.peek().copied() {
            if character.is_whitespace() {
                break;
            }
            if character == '"' {
                return Err(message("Put quotes around the whole filter value."));
            }
            value.push(character);
            chars.next();
        }
    }
    if value.trim().is_empty() {
        return Err(message("Enter a value after each filter."));
    }
    Ok(value)
}

fn parse_filter(key: &str, value: &str) -> Result<Filter, Error> {
    let folded = fold(value.trim());
    match key.to_ascii_lowercase().as_str() {
        "tag" => Ok(Filter::Tag(folded)),
        "topic" => Ok(Filter::Topic(folded)),
        "author" => Ok(Filter::Author(folded)),
        "series" => Ok(Filter::Series(folded)),
        "collection" => Ok(Filter::Collection(folded)),
        "status" => match folded.as_str() {
            "unread" => Ok(Filter::Status(Status::Unread)),
            "reading" => Ok(Filter::Status(Status::Reading)),
            "completed" => Ok(Filter::Status(Status::Completed)),
            _ => Err(message(
                "Use status:unread, status:reading, or status:completed.",
            )),
        },
        "has" if folded == "images" => Ok(Filter::HasImages),
        "has" => Err(message(
            "Use has:images to find articles with local images.",
        )),
        _ => Err(message(format!("Unknown search filter “{key}”."))),
    }
}

fn snippets(raw: &str) -> Vec<Snippet> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut hit = false;
    for character in raw.chars() {
        if character == HIT_START || character == HIT_END {
            if !text.is_empty() {
                parts.push(Snippet {
                    text: std::mem::take(&mut text),
                    hit,
                });
            }
            hit = character == HIT_START;
        } else {
            text.push(character);
        }
    }
    if !text.is_empty() {
        parts.push(Snippet { text, hit });
    }
    parts
}

pub fn search(db: &Connection, input: &str, offset: Option<u32>) -> Result<SearchPage, Error> {
    let query = parse(input)?;
    let offset = offset.unwrap_or_default();
    if offset > 100_000 {
        return Err(message("The search page is outside the supported range."));
    }
    let mut arguments: Vec<Value> = Vec::new();
    // Every user term is an FTS string literal, even if it looks like an operator.
    let expression = (!query.terms.is_empty()).then(|| {
        query
            .terms
            .iter()
            .map(|word| format!("\"{}\"", word.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ")
    });
    let mut sql = if let Some(expression) = &expression {
        arguments.push(expression.clone().into());
        String::from(
            "WITH ranked AS MATERIALIZED (
               SELECT a.row_id, bm25(articles_fts, 8.0, 4.0, 1.0) AS score
               FROM articles_fts JOIN articles a ON a.row_id = articles_fts.rowid
               LEFT JOIN reading_state r ON r.article_id = a.id
               WHERE a.available = 1 AND articles_fts MATCH ?",
        )
    } else {
        String::from(
            "SELECT a.id, a.title, a.author, '' FROM articles a
             LEFT JOIN reading_state r ON r.article_id = a.id WHERE a.available = 1",
        )
    };
    for filter in query.filters {
        let (clause, value) = match filter {
            Filter::Tag(value) => (
                "EXISTS (SELECT 1 FROM article_tags m JOIN tags t ON t.id = m.tag_id WHERE m.article_id = a.id AND t.normalized_name = ?)",
                Some(value),
            ),
            Filter::Topic(value) => (
                "EXISTS (WITH RECURSIVE tree(id) AS (
                    SELECT id FROM topics WHERE normalized_name = ?
                    UNION SELECT t.id FROM topics t JOIN tree p ON t.parent_id = p.id
                ) SELECT 1 FROM article_topics m JOIN tree ON tree.id = m.topic_id WHERE m.article_id = a.id)",
                Some(value),
            ),
            Filter::Author(value) => ("instr(folio_fold(coalesce(a.author, '')), ?) > 0", Some(value)),
            Filter::Status(value) => ("coalesce(r.status, 'unread') = ?", Some(value.as_str().to_owned())),
            Filter::Series(value) => (
                "EXISTS (SELECT 1 FROM series_members m JOIN series s ON s.id = m.series_id WHERE m.article_id = a.id AND s.normalized_name = ?)",
                Some(value),
            ),
            Filter::Collection(value) => (
                "EXISTS (SELECT 1 FROM collection_members m JOIN collections c ON c.id = m.collection_id WHERE m.article_id = a.id AND c.normalized_name = ?)",
                Some(value),
            ),
            Filter::HasImages => ("a.cover_path IS NOT NULL", None),
        };
        sql.push_str(" AND ");
        sql.push_str(clause);
        if let Some(value) = value {
            arguments.push(value.into());
        }
    }
    arguments.push(((PAGE_SIZE + 1) as i64).into());
    arguments.push(i64::from(offset).into());
    if let Some(expression) = expression {
        // Snippets inspect document content. Ask FTS5 for those fragments only
        // after the ranked page is fixed, even for very common search terms.
        sql.push_str(
            " ORDER BY score, a.row_id DESC LIMIT ? OFFSET ?)
              SELECT a.id, a.title, a.author, coalesce((
                SELECT snippet(articles_fts, -1, char(30), char(31), '…', 24)
                FROM articles_fts WHERE rowid = ranked.row_id AND articles_fts MATCH ?
              ), '')
              FROM ranked JOIN articles a ON a.row_id = ranked.row_id
              ORDER BY ranked.score, ranked.row_id DESC",
        );
        arguments.push(expression.into());
    } else {
        sql.push_str(
            " ORDER BY r.last_opened_at DESC, a.imported_at DESC, a.row_id DESC LIMIT ? OFFSET ?",
        );
    }
    let mut statement = db.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(arguments), |row| {
        let raw: String = row.get(3)?;
        Ok(SearchHit {
            id: row.get(0)?,
            title: row.get(1)?,
            author: row.get(2)?,
            snippet: snippets(&raw),
        })
    })?;
    let mut hits = rows.collect::<Result<Vec<_>, _>>()?;
    let next = (hits.len() > PAGE_SIZE).then_some(offset + PAGE_SIZE as u32);
    hits.truncate(PAGE_SIZE);
    Ok(SearchPage { hits, next })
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
    fn reads_quoted_filters_and_treats_fts_syntax_as_literal_text() {
        let query =
            parse(r#"auto "scale out" tag:"Cloud Systems" author:"Léa" status:reading"#).unwrap();
        assert_eq!(query.terms, ["auto", "scale out"]);
        assert_eq!(
            query.filters,
            [
                Filter::Tag("cloud systems".into()),
                Filter::Author("léa".into()),
                Filter::Status(Status::Reading),
            ]
        );
        assert!(parse("unknown:value").is_err());
        assert!(parse("tag:").is_err());
        assert!(parse("author:\"unclosed").is_err());
        assert!(parse("status:finished").is_err());
        assert_eq!(
            parse(r#""a \"quote\"" OR prefix*"#).unwrap().terms,
            ["a \"quote\"", "OR", "prefix*"]
        );
    }

    #[test]
    fn ranks_and_filters_results_and_returns_structured_highlights() {
        let data = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(data.path()).unwrap();
        let vault = repo.select(folder.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        fs::write(
            vault.path.join("a.md"),
            "# Autoscaling\n\nAuthor: Léa\n\nA practical guide.",
        )
        .unwrap();
        fs::write(
            vault.path.join("b.md"),
            "# Practical guide\n\nAn example of autoscaling.",
        )
        .unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let result = search(&db, "autoscaling", None).unwrap();
        assert_eq!(result.hits.len(), 2);
        assert_eq!(result.hits[0].title, "Autoscaling");
        assert_eq!(result.hits[0].author.as_deref(), Some("Léa"));
        assert!(result.hits[0]
            .snippet
            .iter()
            .any(|part| part.hit && part.text.to_lowercase() == "autoscaling"));
        let first = result.hits[0].id.clone();
        let tag = organization::apply(
            &mut db,
            Change::SaveGroup {
                group: Group::Tag,
                id: None,
                name: "Cloud Systems".into(),
            },
        )
        .unwrap()
        .unwrap();
        organization::apply(
            &mut db,
            Change::AssignTag {
                article_id: first.clone(),
                tag_id: tag,
                included: true,
            },
        )
        .unwrap();
        organization::apply(
            &mut db,
            Change::SetStatus {
                article_id: first.clone(),
                status: Status::Reading,
            },
        )
        .unwrap();
        let result = search(
            &db,
            r#"tag:"cloud systems" author:"LÉA" status:reading"#,
            None,
        )
        .unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].id, first);
        assert!(search(&db, "autoscaling status:completed", None)
            .unwrap()
            .hits
            .is_empty());
        assert!(search(&db, "autoscaling OR testing", None)
            .unwrap()
            .hits
            .is_empty());
    }

    #[test]
    fn paginates_ranked_results_with_a_stable_tie_break() {
        let data = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(data.path()).unwrap();
        let vault = repo.select(folder.path(), false).unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        for i in 0..28 {
            fs::write(
                vault.path.join(format!("{i}.md")),
                "# Term\n\nOne shared term.",
            )
            .unwrap();
        }
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        let first = search(&db, "term", None).unwrap();
        let second = search(&db, "term", first.next).unwrap();
        assert_eq!(first.hits.len(), PAGE_SIZE);
        assert_eq!(second.hits.len(), 3);
        assert!(second.next.is_none());
        assert!(second
            .hits
            .iter()
            .all(|item| first.hits.iter().all(|seen| seen.id != item.id)));
    }
}
