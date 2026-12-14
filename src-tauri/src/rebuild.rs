use std::path::Path;

use rusqlite::{params, Connection, TransactionBehavior};

use crate::{
    document::{read_document, safe_file},
    error::Error,
};

pub fn search_index(
    db: &mut Connection,
    root: &Path,
    cancelled: impl Fn() -> bool,
    progress: impl Fn(u64),
) -> Result<bool, Error> {
    let rows = {
        let mut query = db.prepare(
            "SELECT row_id, relative_path FROM articles WHERE available = 1 ORDER BY row_id",
        )?;
        let rows = query.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    db.execute_batch("DROP TABLE IF EXISTS temp.folio_rebuilt_fts;
        CREATE TEMP TABLE folio_rebuilt_fts (id INTEGER PRIMARY KEY, title TEXT, author TEXT, body TEXT);")?;
    let result = (|| {
        let stage = db.transaction()?;
        {
            let mut insert =
                stage.prepare("INSERT INTO temp.folio_rebuilt_fts VALUES (?1, ?2, ?3, ?4)")?;
            for (number, (row_id, relative)) in rows.into_iter().enumerate() {
                if cancelled() {
                    return Ok(false);
                }
                let file =
                    safe_file(root, Path::new(&relative)).ok_or(Error::ArticleUnavailable)?;
                let document = read_document(&file)?;
                insert.execute(params![
                    row_id,
                    document.title,
                    document.author,
                    document.body
                ])?;
                progress(number as u64 + 1);
            }
        }
        stage.commit()?;
        if cancelled() {
            return Ok(false);
        }
        let publish = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        publish.execute_batch(
            "DROP TABLE articles_fts;
             CREATE VIRTUAL TABLE articles_fts USING fts5(title, author, body);
             INSERT INTO articles_fts(rowid, title, author, body)
                SELECT id, title, author, body FROM temp.folio_rebuilt_fts;",
        )?;
        if cancelled() {
            return Ok(false);
        }
        publish.commit()?;
        Ok(true)
    })();
    db.execute_batch("DROP TABLE IF EXISTS temp.folio_rebuilt_fts;")?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Repository, library::reconcile, search::search};
    use std::{cell::Cell, fs};

    #[test]
    fn aborts_without_replacing_search_and_rebuilds_without_touching_metadata() {
        let storage = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let mut repo = Repository::open(storage.path()).unwrap();
        let vault = repo.select(folder.path(), false).unwrap();
        let file = vault.path.join("routing.md");
        fs::write(&file, "# Routing").unwrap();
        let mut db = repo.library(&vault.id).unwrap();
        reconcile(&mut db, &vault.path, || false, |_| {}).unwrap();
        db.execute("INSERT INTO reading_state (article_id,status,favorite) SELECT id,'reading',1 FROM articles", []).unwrap();
        fs::write(&file, "# Storage").unwrap();
        let cancel = Cell::new(false);
        assert!(
            !search_index(&mut db, &vault.path, || cancel.get(), |_| cancel.set(true)).unwrap()
        );
        assert_eq!(search(&db, "routing", None).unwrap().hits.len(), 1);
        fs::write(&file, [0xff, 0xff]).unwrap();
        assert!(search_index(&mut db, &vault.path, || false, |_| {}).is_err());
        assert_eq!(search(&db, "routing", None).unwrap().hits.len(), 1);
        fs::write(&file, "# Storage").unwrap();
        assert!(search_index(&mut db, &vault.path, || false, |_| {}).unwrap());
        assert!(search(&db, "routing", None).unwrap().hits.is_empty());
        assert_eq!(search(&db, "storage", None).unwrap().hits.len(), 1);
        let state = db
            .query_row("SELECT status, favorite FROM reading_state", [], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))
            })
            .unwrap();
        assert_eq!(state, ("reading".to_owned(), true));
    }
}
