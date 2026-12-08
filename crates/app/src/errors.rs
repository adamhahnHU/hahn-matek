//! Library error → [`CommandError`] mapping (stable codes only; no raw messages cross the IPC boundary).

use hm_ai::AiError;
use hm_store::StoreError;

use crate::CommandError;

impl From<StoreError> for CommandError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound => CommandError::NotFound,
            StoreError::InvalidInput { field } => CommandError::InvalidInput { field },
            StoreError::Pack(p) => CommandError::PackRejected {
                message_hu: p.message_hu(),
            },
            StoreError::SchemaTooNew { .. } => CommandError::SchemaTooNew,
            StoreError::Sqlite(_) | StoreError::Corrupt { .. } | StoreError::Io(_) => CommandError::Storage,
        }
    }
}

impl From<AiError> for CommandError {
    fn from(e: AiError) -> Self {
        match e {
            AiError::Offline => CommandError::AiOffline,
            AiError::KeyMissing => CommandError::AiKeyMissing,
            AiError::InvalidKey => CommandError::AiInvalidKey,
            AiError::Quota { .. } => CommandError::AiQuota,
            AiError::Timeout => CommandError::AiTimeout,
            AiError::ModelNotFound => CommandError::AiModelNotFound,
            AiError::ModelLacksVision => CommandError::AiModelLacksVision,
            AiError::BadResponse => CommandError::AiBadResponse,
            AiError::Server => CommandError::AiServer,
        }
    }
}

impl From<hm_diagrams::DiagramError> for CommandError {
    fn from(reason: hm_diagrams::DiagramError) -> Self {
        CommandError::Diagram { reason }
    }
}

impl From<hm_export::ExportError> for CommandError {
    fn from(_: hm_export::ExportError) -> Self {
        CommandError::ExportFailed
    }
}

/// JSON (de)serialization of command arguments.
pub(crate) fn invalid_args(_: serde_json::Error) -> CommandError {
    CommandError::InvalidArgs
}
