//! AI Feladatsor Összeállító (Addendum C). Command handlers for: `compose_worksheet`, `composer_swap`.
//! Contract types: [`crate::contracts`]. Stubs until the workstream lands.

use serde_json::Value;

use crate::{AppService, CommandError, EventSink};

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct ComposerState {}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    _svc: &AppService,
    cmd: &str,
    _args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "compose_worksheet" | "composer_swap" => Some(Err(CommandError::NotImplemented)),
        _ => None,
    }
}
