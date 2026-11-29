//! Hahn-Matek Desktop Studio shell (ADR-001). Keep this crate thin: wiring and the single `call` IPC command only;
//! domain logic belongs in the `hm-*` crates and `hm-app`.

mod commands;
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
        .setup(|app| {
            let dirs = paths::DataDirs::resolve(app.handle())?;
            dirs.ensure()?;
            let service = match AppService::open(dirs.root()) {
                Ok(s) => Arc::new(s),
                Err(_) => {
                    app.dialog()
                        .message(STARTUP_ERROR_HU)
                        .title("Hahn-Matek")
                        .kind(MessageDialogKind::Error)
                        .blocking_show();
                    return Err("startup failed".into());
                }
            };
            // Typst fonts/library load off the UI thread so the first export is fast.
            std::thread::spawn(AppService::warm_up_export);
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
