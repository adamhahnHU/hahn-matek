//! Hahn-Matek Desktop Studio shell (ADR-001). Keep this crate thin: wiring and IPC commands only;
//! domain logic belongs in the `hm-*` crates.

mod commands;
mod paths;

use std::sync::Mutex;

use tauri::Manager;

/// Shared application state.
pub struct AppState {
    pub store: Mutex<hm_store::Store>,
}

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
        .setup(|app| {
            let dirs = paths::DataDirs::resolve(app.handle())?;
            dirs.ensure()?;
            let store = hm_store::Store::open(&dirs.database())?;
            app.manage(AppState {
                store: Mutex::new(store),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::app_status])
        .run(tauri::generate_context!());

    if let Err(err) = result {
        // No console in release builds; Phase 1 adds a Hungarian native error dialog + log file.
        eprintln!("Hahn-Matek failed to start: {err}");
        std::process::exit(1);
    }
}
