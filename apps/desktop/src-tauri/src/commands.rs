//! IPC commands. Errors cross the boundary as stable codes; the frontend maps them to Hungarian copy.

use serde::Serialize;
use tauri::State;

use crate::AppState;

#[derive(Debug, Serialize)]
pub struct AppStatus {
    version: &'static str,
    schema_version: i64,
    counts: hm_store::model::Counts,
}

#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum CommandError {
    #[error("storage unavailable")]
    Storage,
}

#[tauri::command]
pub fn app_status(state: State<'_, AppState>) -> Result<AppStatus, CommandError> {
    let store = state.store.lock().map_err(|_| CommandError::Storage)?;
    let counts = store.counts().map_err(|_| CommandError::Storage)?;
    Ok(AppStatus {
        version: env!("CARGO_PKG_VERSION"),
        schema_version: hm_store::SCHEMA_VERSION,
        counts,
    })
}
