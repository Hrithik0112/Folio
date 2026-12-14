use std::{path::PathBuf, sync::Mutex};

use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

use crate::{
    backup::{self, Backup, ConflictPolicy, Plan, Preview, Summary},
    catalog_commands,
    db::Vault,
    error::{CommandError, Error},
    jobs::Job,
    AppState,
};

struct Pending {
    vault: Vault,
    backup: Backup,
    plan: Plan,
}

#[derive(Default)]
pub struct RestoreSession(Mutex<Option<Pending>>);

fn picker(app: &AppHandle, title: &str) -> FileDialogBuilder<tauri::Wry> {
    let mut picker = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter("Folio metadata backup", &["json"]);
    if let Some(window) = app.get_webview_window("main") {
        picker = picker.set_parent(&window);
    }
    picker
}

async fn choose(app: &AppHandle, save: bool) -> Result<Option<PathBuf>, CommandError> {
    let app = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        let selected = if save {
            picker(&app, "Export Folio Metadata Backup")
                .set_file_name("Folio-backup.json")
                .blocking_save_file()
        } else {
            picker(&app, "Preview Folio Metadata Backup").blocking_pick_file()
        };
        selected
            .map(|path| path.into_path().map_err(|_| Error::InvalidPath))
            .transpose()
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(path)
}

#[tauri::command]
pub async fn create_backup(
    app: AppHandle,
    vault_id: String,
) -> Result<Option<Summary>, CommandError> {
    let Some(path) = choose(&app, true).await? else {
        return Ok(None);
    };
    catalog_commands::active(app, vault_id, move |db, vault, _| {
        let backup = backup::capture(db, &vault)?;
        backup::write(&path, &backup)?;
        Ok(Some(backup.summary()))
    })
    .await
}

#[tauri::command]
pub async fn preview_restore(
    app: AppHandle,
    vault_id: String,
) -> Result<Option<Preview>, CommandError> {
    let Some(path) = choose(&app, false).await? else {
        return Ok(None);
    };
    catalog_commands::active(app, vault_id, move |db, vault, handle| {
        let backup = backup::read(&path)?;
        let plan = backup::preview(db, &vault, &backup)?;
        let output = plan.preview.clone();
        let state = handle.state::<AppState>();
        *state.restore.0.lock().map_err(|_| Error::Worker)? = Some(Pending {
            vault,
            backup,
            plan,
        });
        Ok(Some(output))
    })
    .await
}

#[tauri::command]
pub async fn restore_backup(
    app: AppHandle,
    vault_id: String,
    token: String,
    policy: ConflictPolicy,
) -> Result<usize, CommandError> {
    catalog_commands::active(app, vault_id, move |db, vault, handle| {
        let state = handle.state::<AppState>();
        let pending = {
            let mut slot = state.restore.0.lock().map_err(|_| Error::Worker)?;
            if !slot.as_ref().is_some_and(|pending| {
                pending.plan.preview.token == token
                    && pending.vault.id == vault.id
                    && pending.vault.path == vault.path
            }) {
                return Err(Error::Maintenance(
                    "Preview this backup again before restoring.",
                ));
            }
            slot.take().ok_or(Error::Worker)?
        };
        backup::restore(db, &vault, &pending.backup, &pending.plan, policy)
    })
    .await
}

#[tauri::command]
pub fn discard_restore(state: State<'_, AppState>, token: String) {
    if let Ok(mut slot) = state.restore.0.lock() {
        if slot
            .as_ref()
            .is_some_and(|pending| pending.plan.preview.token == token)
        {
            *slot = None;
        }
    }
}

#[tauri::command]
pub async fn rebuild_index(app: AppHandle, vault_id: String) -> Result<Job, CommandError> {
    catalog_commands::active(app, vault_id, move |_, vault, handle| {
        let state = handle.state::<AppState>();
        let repository = state.repository.lock().map_err(|_| Error::Worker)?;
        if state.imports.running() {
            return Err(Error::Maintenance(
                "Finish the current import before rebuilding search.",
            ));
        }
        let active = repository.active()?;
        if !active.is_some_and(|active| {
            active.id == vault.id && active.path == vault.path && active.available
        }) {
            return Err(Error::Unavailable);
        }
        Ok(state.jobs.rebuild(
            vault.path,
            repository.library(&vault.id)?,
            repository.work_lock(&vault.id)?,
        ))
    })
    .await
}
