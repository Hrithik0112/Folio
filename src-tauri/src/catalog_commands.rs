use std::path::Path;

use rusqlite::Connection;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::{
    db::Vault,
    document::safe_file,
    error::{CommandError, Error},
    organization::{self, ArticleOrganization, Change, Overview, SeriesDetails},
    search::{self, SearchPage},
    AppState,
};

pub(crate) async fn active<T: Send + 'static>(
    app: AppHandle,
    vault_id: String,
    operation: impl FnOnce(&mut Connection, Vault, &AppHandle) -> Result<T, Error> + Send + 'static,
) -> Result<T, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let repository = state.repository.lock().map_err(|_| Error::Worker)?;
        let vault = repository
            .active()?
            .filter(|vault| vault.available && vault.id == vault_id)
            .ok_or(Error::Unavailable)?;
        let mut db = repository.library(&vault.id)?;
        drop(repository);
        operation(&mut db, vault, &app)
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

#[tauri::command]
pub async fn search_articles(
    app: AppHandle,
    vault_id: String,
    query: String,
    offset: Option<u32>,
) -> Result<SearchPage, CommandError> {
    active(app, vault_id, move |db, _, _| {
        search::search(db, &query, offset)
    })
    .await
}

#[tauri::command]
pub async fn organization_overview(
    app: AppHandle,
    vault_id: String,
) -> Result<Overview, CommandError> {
    active(app, vault_id, |db, _, _| {
        let snapshot = db.transaction()?;
        organization::overview(&snapshot)
    })
    .await
}

#[tauri::command]
pub async fn article_organization(
    app: AppHandle,
    vault_id: String,
    article_id: String,
) -> Result<ArticleOrganization, CommandError> {
    active(app, vault_id, move |db, _, _| {
        let snapshot = db.transaction()?;
        organization::article_organization(&snapshot, &article_id)
    })
    .await
}

#[tauri::command]
pub async fn series_details(
    app: AppHandle,
    vault_id: String,
    series_id: String,
) -> Result<SeriesDetails, CommandError> {
    active(app, vault_id, move |db, _, _| {
        organization::series_details(db, &series_id)
    })
    .await
}

#[tauri::command]
pub async fn change_organization(
    app: AppHandle,
    vault_id: String,
    change: Change,
) -> Result<Option<String>, CommandError> {
    active(app, vault_id, move |db, _, _| {
        organization::apply(db, change)
    })
    .await
}

#[tauri::command]
pub async fn reveal_article(
    app: AppHandle,
    vault_id: String,
    article_id: String,
) -> Result<(), CommandError> {
    active(app, vault_id, move |db, vault, app| {
        let path = db
            .query_row(
                "SELECT relative_path FROM articles WHERE id = ?1 AND available = 1",
                [article_id],
                |row| row.get::<_, String>(0),
            )
            .map_err(|error| match error {
                rusqlite::Error::QueryReturnedNoRows => Error::ArticleUnavailable,
                error => error.into(),
            })?;
        let file = safe_file(&vault.path, Path::new(&path)).ok_or(Error::ArticleUnavailable)?;
        app.opener()
            .reveal_item_in_dir(file)
            .map_err(|_| Error::Organization("Folio could not reveal this article in Finder."))
    })
    .await
}
