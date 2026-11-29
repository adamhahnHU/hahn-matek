//! Problem Pack + legacy Word importers (ADR-006, ADR-012). Command handlers for: `preview_pack`, `import_pack_bytes`, `import_word`, `import_word_bytes`.
//! Contract types: [`crate::contracts`]. Stubs until the workstream lands.

use serde_json::Value;

use crate::{AppService, CommandError, EventSink};

/// Per-service state owned by this module (held by [`AppService`]).
#[derive(Debug, Default)]
pub(crate) struct ImportState {}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    _svc: &AppService,
    cmd: &str,
    _args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "preview_pack" | "import_pack_bytes" | "import_word" | "import_word_bytes" => {
            Some(Err(CommandError::NotImplemented))
        }
        _ => None,
    }
}
