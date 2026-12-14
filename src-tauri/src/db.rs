use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use uuid::Uuid;

use crate::error::Error;

#[derive(Clone, Debug, Serialize)]
pub struct Vault {
    pub id: String,
    pub name: String,
    pub available: bool,
    #[serde(skip)]
    pub path: PathBuf,
}

impl Vault {
    fn from_path(id: String, path: PathBuf) -> Self {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Library")
            .to_owned();
        let available = fs::read_dir(&path).is_ok();
        Self {
            id,
            name,
            available,
            path,
        }
    }
}

pub struct Repository {
    root: PathBuf,
    registry: Connection,
}

impl Repository {
    pub fn open(root: &Path) -> Result<Self, Error> {
        fs::create_dir_all(root)?;
        Ok(Self {
            root: root.to_owned(),
            registry: Self::migrate(
                &root.join("registry.sqlite"),
                &[include_str!("../migrations/registry.sql")],
            )?,
        })
    }

    fn migrate(path: &Path, migrations: &[&str]) -> Result<Connection, Error> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")?;
        let version: usize = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version == migrations.len() {
            return Ok(connection);
        }
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: usize = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        let pending = migrations
            .get(version..)
            .ok_or(rusqlite::Error::InvalidQuery)?;
        for migration in pending {
            transaction.execute_batch(migration)?;
        }
        if !pending.is_empty() {
            transaction.pragma_update(None, "user_version", migrations.len())?;
        }
        transaction.commit()?;
        Ok(connection)
    }

    pub fn library(&self, id: &str) -> Result<Connection, Error> {
        let folder = self.root.join("vaults").join(id);
        fs::create_dir_all(&folder)?;
        let connection = Self::migrate(
            &folder.join("library.sqlite"),
            &[
                include_str!("../migrations/library.sql"),
                include_str!("../migrations/library_v2.sql"),
                include_str!("../migrations/library_v3.sql"),
                include_str!("../migrations/library_v4.sql"),
            ],
        )?;
        use rusqlite::functions::FunctionFlags;
        connection.create_scalar_function(
            "folio_fold",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |value| Ok(crate::organization::fold(value.get_raw(0).as_str()?)),
        )?;
        Ok(connection)
    }

    pub fn work_lock(&self, id: &str) -> Result<File, Error> {
        let path = self.root.join("vaults").join(id).join("work.lock");
        Ok(OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?)
    }

    pub fn restore(&self) -> Result<Option<Vault>, Error> {
        let vault = self.active()?;
        if let Some(vault) = vault.as_ref().filter(|vault| vault.available) {
            self.library(&vault.id)?;
        }
        Ok(vault)
    }

    pub fn active(&self) -> Result<Option<Vault>, Error> {
        let row: Option<(String, String)> = self
            .registry
            .query_row(
                "SELECT id, path FROM vaults JOIN app_state ON id = active_vault_id",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row.map(|(id, path)| Vault::from_path(id, path.into())))
    }

    pub fn select(&mut self, path: &Path, relink: bool) -> Result<Vault, Error> {
        let path = fs::canonicalize(path).map_err(|_| Error::Unavailable)?;
        fs::read_dir(&path).map_err(|_| Error::Unavailable)?;
        let stored_path = path.to_str().ok_or(Error::InvalidPath)?;
        let existing: Option<String> = self
            .registry
            .query_row(
                "SELECT id FROM vaults WHERE path = ?1",
                [stored_path],
                |row| row.get(0),
            )
            .optional()?;
        let id = if relink {
            let active = self.active()?.ok_or(Error::NoActiveVault)?;
            if existing.as_ref().is_some_and(|id| *id != active.id) {
                return Err(Error::FolderInUse);
            }
            active.id
        } else {
            existing.unwrap_or_else(|| Uuid::new_v4().to_string())
        };
        self.library(&id)?;
        let transaction = self.registry.transaction()?;
        transaction.execute(
            "INSERT INTO vaults (id, path) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET path = excluded.path",
            params![id, stored_path],
        )?;
        transaction.execute(
            "INSERT INTO app_state (singleton, active_vault_id) VALUES (1, ?1)
             ON CONFLICT(singleton) DO UPDATE SET active_vault_id = excluded.active_vault_id",
            [&id],
        )?;
        transaction.commit()?;
        Ok(Vault::from_path(id, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn upgrades_a_phase_one_database_in_place() {
        let storage = tempdir().unwrap();
        let repository = Repository::open(storage.path()).unwrap();
        let id = Uuid::new_v4().to_string();
        let library = storage.path().join("vaults").join(&id);
        fs::create_dir_all(&library).unwrap();
        let previous = Connection::open(library.join("library.sqlite")).unwrap();
        previous
            .execute_batch(include_str!("../migrations/library.sql"))
            .unwrap();
        previous.pragma_update(None, "user_version", 1).unwrap();
        previous
            .execute(
                "INSERT INTO articles (id, relative_path, title) VALUES ('one', 'one.md', 'One')",
                [],
            )
            .unwrap();
        previous
            .execute(
                "INSERT INTO reading_state (article_id, favorite) VALUES ('one', 1)",
                [],
            )
            .unwrap();
        drop(previous);
        let upgraded = repository.library(&id).unwrap();
        let favorite: bool = upgraded.query_row("SELECT r.favorite FROM reading_state r JOIN articles a ON a.id = r.article_id WHERE a.thumbnail IS NULL", [], |row| row.get(0)).unwrap();
        assert!(favorite);
        let version: u32 = upgraded
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 4);
    }

    #[test]
    fn restore_and_relink_preserve_library_identity_and_fts() {
        let data = tempdir().unwrap();
        let folders = tempdir().unwrap();
        let original = folders.path().join("Original");
        let moved = folders.path().join("Moved");
        fs::create_dir(&original).unwrap();
        fs::write(original.join("note.md"), "# Local note\n").unwrap();

        let mut repository = Repository::open(data.path()).unwrap();
        assert!(repository.restore().unwrap().is_none());
        let vault = repository.select(&original, false).unwrap();
        let library = repository.library(&vault.id).unwrap();
        library
            .execute(
                "INSERT INTO articles_fts (title, body) VALUES ('Test', 'routing')",
                [],
            )
            .unwrap();
        drop(repository);
        fs::rename(original, &moved).unwrap();

        let mut repository = Repository::open(data.path()).unwrap();
        let missing = repository.restore().unwrap().unwrap();
        assert!(!missing.available);
        assert_eq!(missing.id, vault.id);
        let relinked = repository.select(&moved, true).unwrap();
        assert!(relinked.available);
        assert_eq!(relinked.id, vault.id);
        assert_eq!(fs::read_dir(&moved).unwrap().count(), 1);
        let count: i64 = repository
            .library(&relinked.id)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM articles_fts WHERE articles_fts MATCH 'routing'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }
}
