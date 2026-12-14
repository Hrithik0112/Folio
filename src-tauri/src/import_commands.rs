use std::{fs::File, path::PathBuf};

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::{
    db::Vault,
    error::{CommandError, Error},
    importer::{DuplicatePolicy, Report},
    library::{self, Cursor, LibraryFilter, Page, Sort, View},
    AppState,
};

fn active(state: &AppState, expected: Option<&str>) -> Result<(Vault, Connection, File), Error> {
    let repository = state.repository.lock().map_err(|_| Error::Worker)?;
    let vault = repository.active()?.ok_or(Error::NoActiveVault)?;
    if !vault.available || expected.is_some_and(|id| id != vault.id) {
        return Err(Error::Unavailable);
    }
    let db = repository.library(&vault.id)?;
    let lock = repository.work_lock(&vault.id)?;
    Ok((vault, db, lock))
}

#[tauri::command]
pub async fn list_articles(
    app: AppHandle,
    vault_id: String,
    view: View,
    sort: Sort,
    cursor: Option<Cursor>,
    filter: Option<LibraryFilter>,
) -> Result<Page, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let (_, mut db, _) = active(&app.state::<AppState>(), Some(&vault_id))?;
        let transaction = db.transaction().map_err(Error::from)?;
        library::library_page(&transaction, view, sort, cursor, filter.unwrap_or_default())
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

#[tauri::command]
pub async fn choose_import(
    app: AppHandle,
    folder: bool,
    policy: DuplicatePolicy,
) -> Result<Option<Report>, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (original, _, _) = active(&state, None)?;
        if state.imports.running() {
            return Err(Error::ImportBusy);
        }
        let mut picker = app.dialog().file().set_title(if folder {
            "Import Folder"
        } else {
            "Import Markdown or ZIP"
        });
        if let Some(window) = app.get_webview_window("main") {
            picker = picker.set_parent(&window);
        }
        let picked = if folder {
            picker.blocking_pick_folders()
        } else {
            picker
                .add_filter("Markdown and ZIP", &["md", "markdown", "zip"])
                .blocking_pick_files()
        };
        let Some(picked) = picked else {
            return Ok(None);
        };
        let paths = picked
            .into_iter()
            .map(|path| path.into_path().map_err(|_| Error::InvalidPath))
            .collect::<Result<Vec<_>, _>>()?;
        let (vault, db, lock) = active(&state, Some(&original.id))?;
        state
            .imports
            .start(paths, policy, vault, db, lock)
            .map(Some)
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

#[tauri::command]
pub fn import_status(state: State<'_, AppState>) -> Option<Report> {
    state.imports.report()
}

#[tauri::command]
pub fn cancel_import(state: State<'_, AppState>, id: String) {
    state.imports.cancel(&id);
}

#[tauri::command]
pub async fn retry_import(app: AppHandle, id: String) -> Result<Report, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let (vault, db, lock) = active(&state, None)?;
        state.imports.retry(&id, vault, db, lock)
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

#[derive(Clone, Serialize)]
#[serde(untagged)]
enum DropResult {
    Report(Report),
    Failure(String),
}

pub fn handle_drop(app: AppHandle, paths: Vec<PathBuf>) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let result = active(&state, None).and_then(|(vault, db, lock)| {
            state
                .imports
                .start(paths, DuplicatePolicy::Skip, vault, db, lock)
        });
        let payload = match result {
            Ok(report) => DropResult::Report(report),
            Err(error) => DropResult::Failure(error.to_string()),
        };
        let _ = app.emit_to("main", "import:dropped", payload);
    });
}
