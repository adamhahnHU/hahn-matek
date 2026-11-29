//! Per-problem variants „Másik változat” (Addendum B). Command handlers for: `mutate_item`, `save_item_to_bank`.
//! Contract types: [`crate::contracts`]. Stubs until the workstream lands.

use serde_json::Value;

use crate::{AppService, CommandError, EventSink};

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct VariantState {}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    _svc: &AppService,
    cmd: &str,
    _args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "mutate_item" | "save_item_to_bank" => Some(Err(CommandError::NotImplemented)),
        _ => None,
    }
}
