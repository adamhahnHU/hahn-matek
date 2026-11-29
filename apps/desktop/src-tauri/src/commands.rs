//! The single IPC command: forwards `{cmd, args}` to the application service (ADR-015).

use hm_app::{CommandError, EventSink};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

/// Emits backend events (e.g. `group_b_progress`) as Tauri events.
struct TauriEvents(AppHandle);

impl EventSink for TauriEvents {
    fn emit(&self, name: &str, payload: Value) {
        let _ = self.0.emit(name, payload);
    }
}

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
