//! The single IPC command: forwards `{cmd, args}` to the application service (ADR-015).

use hm_app::CommandError;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::AppState;
use crate::events::TauriEvents;

#[tauri::command]
pub async fn call(
    app: AppHandle,
    state: State<'_, AppState>,
    cmd: String,
    args: Option<Value>,
) -> Result<Value, CommandError> {
    let service = state.service.clone();
    service
        .call(&cmd, args.unwrap_or(Value::Null), &TauriEvents(app))
        .await
}
