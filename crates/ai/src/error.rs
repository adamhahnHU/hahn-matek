//! Router error type. Variants are stable codes: `hm-app` maps them to `CommandError` / `ConnectionResult` and the
//! frontend picks the Hungarian copy. No variant carries raw HTTP text, prompts or keys.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum AiError {
    /// The host could not be reached (DNS failure, connection refused, TLS setup failure).
    #[error("AI host unreachable")]
    Offline,
    /// No key is stored for the provider of the configured model.
    #[error("no API key configured")]
    KeyMissing,
    /// The provider rejected the key (401/403, or Gemini's `API_KEY_INVALID`).
    #[error("API key rejected")]
    InvalidKey,
    /// Rate limit or exhausted balance (429; DeepSeek 402). `retry_after` in seconds when the host says so.
    #[error("quota exhausted")]
    Quota { retry_after: Option<u64> },
    /// The request exceeded the tier's timeout.
    #[error("request timed out")]
    Timeout,
    /// The host does not know the configured model ID (404).
    #[error("model not found")]
    ModelNotFound,
    /// The request carries images but no vision-capable model could serve it. Raised before any network call.
    #[error("model does not accept images")]
    ModelLacksVision,
    /// The answer was unusable: unparsable, schema-invalid after the repair retry, refused or blocked.
    #[error("unusable AI response")]
    BadResponse,
    /// 5xx / overloaded.
    #[error("AI service error")]
    Server,
}

impl AiError {
    /// The stable code (same string as the serialized `code` tag).
    pub fn code(&self) -> &'static str {
        match self {
            AiError::Offline => "offline",
            AiError::KeyMissing => "key_missing",
            AiError::InvalidKey => "invalid_key",
            AiError::Quota { .. } => "quota",
            AiError::Timeout => "timeout",
            AiError::ModelNotFound => "model_not_found",
            AiError::ModelLacksVision => "model_lacks_vision",
            AiError::BadResponse => "bad_response",
            AiError::Server => "server",
        }
    }

    /// Errors after which the router may try the tier's other vendor (ADR-009: outages, quota, unreachable host).
    pub fn allows_failover(&self) -> bool {
        matches!(
            self,
            AiError::Server | AiError::Timeout | AiError::Quota { .. } | AiError::Offline
        )
    }
}
