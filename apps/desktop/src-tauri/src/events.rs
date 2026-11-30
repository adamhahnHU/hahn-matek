//! Backend → window events, plus the native notification for finished phone photos (ADR-010).

use hm_app::EventSink;
use hm_app::contracts::INBOX_READY_EVENT;
use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

const NOTIFICATION_TITLE: &str = "Hahn-Matek";
const NOTIFICATION_BODY: &str = "Új feladat feldolgozva a telefonról!";

/// Forwards every backend event to the window; `inbox_ready` additionally raises a native notification.
pub struct TauriEvents(pub AppHandle);

impl EventSink for TauriEvents {
    fn emit(&self, name: &str, payload: Value) {
        if name == INBOX_READY_EVENT {
            let _ = self
                .0
                .notification()
                .builder()
                .title(NOTIFICATION_TITLE)
                .body(NOTIFICATION_BODY)
                .show();
        }
        let _ = self.0.emit(name, payload);
    }
}
