//! Telegram capture bridge + Capture Inbox (ADR-010, ADR-011). Command handlers for: `telegram_status`, `telegram_set_token`, `telegram_start_pairing`, `telegram_unpair`, `list_inbox`, `inbox_drop_photo`, `inbox_retry`, `inbox_commit`, `inbox_discard`.
//! Contract types: [`crate::contracts`]. Stubs until the workstream lands.

use serde_json::Value;

use crate::{AppService, CommandError, EventSink};

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct CaptureState {}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    _svc: &AppService,
    cmd: &str,
    _args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "telegram_status"
        | "telegram_set_token"
        | "telegram_start_pairing"
        | "telegram_unpair"
        | "list_inbox"
        | "inbox_drop_photo"
        | "inbox_retry"
        | "inbox_commit"
        | "inbox_discard" => Some(Err(CommandError::NotImplemented)),
        _ => None,
    }
}
