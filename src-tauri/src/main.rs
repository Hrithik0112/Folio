#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod db;
mod document;
mod error;
mod import_commands;
mod importer;
mod jobs;
mod library;
mod reader;

use std::sync::Mutex;

use db::{Repository, Vault};
use error::{CommandError, Error};
use jobs::{Job, Jobs};
use serde::{Deserialize, Serialize};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;

struct AppState {
    repository: Mutex<Repository>,
    jobs: Jobs,
    imports: importer::Imports,
    reader: reader::ReaderSessions,
}

#[derive(Serialize)]
struct VaultSelection {
    vault: Vault,
    job: Option<Job>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PickerMode {
    Open,
    Create,
    Relink,
}

fn selection(
    app: &AppHandle,
    operation: impl FnOnce(&mut Repository) -> Result<Option<Vault>, Error>,
) -> Result<Option<VaultSelection>, Error> {
    let state = app.state::<AppState>();
    let mut repository = state.repository.lock().map_err(|_| Error::Worker)?;
    if state.imports.running() {
        return Err(Error::ImportBusy);
    }
    let Some(vault) = operation(&mut repository)? else {
        return Ok(None);
    };
    let job = if vault.available {
        let db = repository.library(&vault.id)?;
        let lock = repository.work_lock(&vault.id)?;
        Some(state.jobs.start(vault.path.clone(), db, lock))
    } else {
        None
    };
    Ok(Some(VaultSelection { vault, job }))
}

#[tauri::command]
async fn restore_vault(app: AppHandle) -> Result<Option<VaultSelection>, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        selection(&app, |repository| repository.restore())
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

#[tauri::command]
async fn choose_vault(
    app: AppHandle,
    mode: PickerMode,
) -> Result<Option<VaultSelection>, CommandError> {
    let result = tauri::async_runtime::spawn_blocking(move || {
        let title = match mode {
            PickerMode::Open => "Open Library",
            PickerMode::Create => "Create Library · Choose or Create a Folder",
            PickerMode::Relink => "Reconnect Library",
        };
        let mut picker = app
            .dialog()
            .file()
            .set_title(title)
            .set_can_create_directories(matches!(mode, PickerMode::Create));
        if let Some(window) = app.get_webview_window("main") {
            picker = picker.set_parent(&window);
        }
        let Some(folder) = picker.blocking_pick_folder() else {
            return Ok::<_, Error>(None);
        };
        let path = folder.into_path().map_err(|_| Error::InvalidPath)?;
        selection(&app, |repository| {
            repository
                .select(&path, matches!(mode, PickerMode::Relink))
                .map(Some)
        })
    })
    .await
    .map_err(|_| Error::Worker)??;
    Ok(result)
}

#[tauri::command]
fn get_job(state: State<'_, AppState>, id: String) -> Option<Job> {
    state.jobs.get(&id)
}

#[tauri::command]
fn cancel_job(state: State<'_, AppState>, id: String) -> Option<Job> {
    state.jobs.cancel(&id)
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let app_menu = Submenu::with_items(
        app,
        "Folio",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, None)?,
        ],
    )?;
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &MenuItem::with_id(
                app,
                "open-library",
                "Open Library…",
                true,
                Some("CmdOrCtrl+O"),
            )?,
            &MenuItem::with_id(
                app,
                "import-files",
                "Import Files…",
                true,
                Some("CmdOrCtrl+I"),
            )?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(
                app,
                "reader-find",
                "Find in Article…",
                true,
                Some("CmdOrCtrl+F"),
            )?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?;
    let view = Submenu::with_items(
        app,
        "View",
        true,
        &[
            &MenuItem::with_id(
                app,
                "reader-focus",
                "Focus Mode",
                true,
                Some("CmdOrCtrl+Shift+F"),
            )?,
            &MenuItem::with_id(
                app,
                "reader-outline",
                "Toggle Outline",
                true,
                Some("CmdOrCtrl+3"),
            )?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window])
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let repository = Repository::open(&app.path().app_data_dir()?)?;
            app.manage(AppState {
                repository: Mutex::new(repository),
                jobs: Jobs::default(),
                imports: importer::Imports::default(),
                reader: reader::ReaderSessions::default(),
            });
            Ok(())
        })
        .menu(menu)
        .on_menu_event(|app, event| {
            if event.id() == "open-library" {
                let _ = app.emit_to("main", "menu:open-library", ());
            } else if event.id() == "import-files" {
                let _ = app.emit_to("main", "menu:import-files", ());
            } else if matches!(
                event.id().as_ref(),
                "reader-find" | "reader-focus" | "reader-outline"
            ) {
                let _ = app.emit_to("main", "menu:reader-action", event.id().as_ref());
            }
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                import_commands::handle_drop(window.app_handle().clone(), paths.clone());
            }
        })
        .invoke_handler(tauri::generate_handler![
            restore_vault,
            choose_vault,
            get_job,
            cancel_job,
            import_commands::list_articles,
            import_commands::choose_import,
            import_commands::import_status,
            import_commands::cancel_import,
            import_commands::retry_import,
            reader::get_reader_article,
            reader::get_reader_image,
            reader::save_reader_position,
            reader::open_reader_link,
            reader::copy_reader_code
        ])
        .run(tauri::generate_context!())
        .expect("could not start Folio");
}
