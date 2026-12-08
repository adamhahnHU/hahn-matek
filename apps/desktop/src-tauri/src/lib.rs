//! Hahn-Matek Desktop Studio shell (ADR-001). Keep this crate thin: wiring and the single `call` IPC command only;
//! domain logic belongs in the `hm-*` crates and `hm-app`.

mod commands;
mod events;
mod paths;

use std::sync::Arc;

use hm_app::AppService;
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// Shared application state.
pub struct AppState {
    pub service: Arc<AppService>,
}

const STARTUP_ERROR_HU: &str = "A Hahn-Matek nem tudott elindulni. Ellenőrizze, hogy a felhasználói mappa írható-e, majd indítsa újra a programot.";
const SCHEMA_TOO_NEW_HU: &str =
    "Az adatbázis a Hahn-Matek egy újabb verziójával készült. Kérjük, indítsa el a legfrissebb verziót.";

/// Starts the desktop application.
pub fn run() {
    let result = tauri::Builder::default()
        // A second launch focuses the existing window (also guarantees a single Telegram poller, ADR-010).
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dirs = paths::DataDirs::resolve(app.handle())?;
            dirs.ensure()?;
            let service = match AppService::open(dirs.root()) {
                Ok(s) => Arc::new(s),
                Err(err) => {
                    eprintln!("Hahn-Matek startup failed: {err:?}");
                    let msg = match err {
                        hm_app::CommandError::SchemaTooNew => SCHEMA_TOO_NEW_HU,
                        _ => STARTUP_ERROR_HU,
                    };
                    app.dialog()
                        .message(msg)
                        .title("Hahn-Matek")
                        .kind(MessageDialogKind::Error)
                        .blocking_show();
                    return Err("startup failed".into());
                }
            };
            // Typst fonts/library load off the UI thread so the first export is fast.
            std::thread::spawn(AppService::warm_up_export);
            // Telegram capture bridge: long polling runs on Tauri's async runtime while the app is open (ADR-010).
            let sink = Arc::new(events::TauriEvents(app.handle().clone()));
            let worker_service = service.clone();
            tauri::async_runtime::block_on(async move { worker_service.start_capture_worker(sink) });
            app.manage(AppState { service });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::call])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        eprintln!("Hahn-Matek failed to start: {err}");
        std::process::exit(1);
    }
}
