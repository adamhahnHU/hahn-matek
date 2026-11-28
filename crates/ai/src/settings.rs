//! Teacher-editable AI settings and their IPC views (ADR-009 §5). Secrets never appear here: keys live in the OS
//! keyring and only their presence (`KeyStatus`) crosses the IPC boundary.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{ProviderKind, Role, Tier};

/// Persisted (non-secret) AI configuration — stored in the `settings` table as one JSON value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiSettings {
    /// Tier 1: Vision OCR, tagging (Phase 3), also quick tasks.
    pub fast: TierConfig,
    /// Tier 2: B Csoport, Modellmegoldás, parity audit.
    pub reasoning: TierConfig,
    /// "Takarékos mód": prefer the cheaper second-vendor models when their key exists.
    pub budget_mode: bool,
    /// Automatic failover to the fallback vendor on outages/quota (only if its key exists).
    pub allow_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TierConfig {
    pub provider: ProviderKind,
    pub base_url: String,
    pub model: String,
    pub timeout_secs: u32,
}

/// Whether a key is stored for a provider (the key itself is never returned).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct KeyStatus {
    pub provider: ProviderKind,
    pub configured: bool,
}

/// A model the Settings picker offers (from the ADR-009 default table).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ModelOption {
    pub tier: Tier,
    pub role: Role,
    pub provider: ProviderKind,
    pub base_url: String,
    pub model: String,
    pub vision: bool,
}

/// Everything the Settings → Mesterséges intelligencia panel needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AiSettingsView {
    pub settings: AiSettings,
    pub keys: Vec<KeyStatus>,
    pub models: Vec<ModelOption>,
    /// False when no OS keyring is available (keys then live only for this session).
    pub keyring_available: bool,
}

/// Result of `[ Kapcsolat tesztelése ]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ConnectionResult {
    Ok,
    KeyMissing,
    InvalidKey,
    Offline,
    Timeout,
    ModelNotFound,
    Quota,
    ServerError,
}
