//! Teacher-editable AI settings and their IPC views (ADR-009 §5). Secrets never appear here: keys live in the OS
//! keyring and only their presence (`KeyStatus`) crosses the IPC boundary.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::secrets::{ALL_PROVIDERS, SecretStore};
use crate::{AiError, DEFAULT_MODELS, ModelDefault, ProviderKind, Role, Tier, default_for};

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
    /// Tier 1 second-vendor model. Absent = automatic from the ADR-009 table (the tier's `Fallback` default, or the
    /// `Primary` default when the teacher moved the primary to the fallback vendor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fast_fallback: Option<TierConfig>,
    /// Tier 2 second-vendor model (same rules as `fast_fallback`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reasoning_fallback: Option<TierConfig>,
}

/// Tier 1 default timeout (OCR / tagging).
pub const FAST_TIMEOUT_SECS: u32 = 60;
/// Tier 2 default timeout (thinking MEDIUM/HIGH derivations).
pub const REASONING_TIMEOUT_SECS: u32 = 180;

impl TierConfig {
    pub fn from_default(m: &ModelDefault, timeout_secs: u32) -> Self {
        Self {
            provider: m.provider,
            base_url: m.base_url.to_string(),
            model: m.model.to_string(),
            timeout_secs,
        }
    }
}

fn tier_default(tier: Tier, timeout: u32) -> TierConfig {
    match default_for(tier, Role::Primary) {
        Some(m) => TierConfig::from_default(m, timeout),
        // Unreachable: the table always has a primary per tier (unit-tested in lib.rs).
        None => TierConfig {
            provider: ProviderKind::Gemini,
            base_url: "https://generativelanguage.googleapis.com".into(),
            model: "gemini-4-hydrogen".into(),
            timeout_secs: timeout,
        },
    }
}

impl Default for AiSettings {
    /// ADR-009 table: `gemini-4-hydrogen` for both tiers, failover on, budget mode off.
    fn default() -> Self {
        Self {
            fast: tier_default(Tier::Fast, FAST_TIMEOUT_SECS),
            reasoning: tier_default(Tier::Reasoning, REASONING_TIMEOUT_SECS),
            budget_mode: false,
            allow_fallback: true,
            fast_fallback: None,
            reasoning_fallback: None,
        }
    }
}

impl AiSettings {
    pub fn tier(&self, tier: Tier) -> &TierConfig {
        match tier {
            Tier::Fast => &self.fast,
            Tier::Reasoning => &self.reasoning,
        }
    }

    /// The tier's second-vendor model: the explicit override, else the first table default (`Fallback`, then
    /// `Primary`) whose provider differs from the configured primary. Inherits the primary's timeout.
    pub fn effective_fallback(&self, tier: Tier) -> Option<TierConfig> {
        let explicit = match tier {
            Tier::Fast => &self.fast_fallback,
            Tier::Reasoning => &self.reasoning_fallback,
        };
        if let Some(f) = explicit {
            return Some(f.clone());
        }
        let primary = self.tier(tier);
        [Role::Fallback, Role::Primary]
            .into_iter()
            .filter_map(|r| default_for(tier, r))
            .find(|m| m.provider != primary.provider)
            .map(|m| TierConfig::from_default(m, primary.timeout_secs))
    }
}

/// Settings picker options, in table order.
pub fn models() -> Vec<ModelOption> {
    DEFAULT_MODELS
        .iter()
        .map(|m| ModelOption {
            tier: m.tier,
            role: m.role,
            provider: m.provider,
            base_url: m.base_url.to_string(),
            model: m.model.to_string(),
            vision: m.vision,
        })
        .collect()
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

impl AiSettingsView {
    /// Builds the panel view; only key *presence* is read from the store.
    pub fn build(settings: AiSettings, secrets: &dyn SecretStore) -> Self {
        Self {
            settings,
            keys: ALL_PROVIDERS
                .iter()
                .map(|p| KeyStatus {
                    provider: *p,
                    configured: secrets.has_key(*p),
                })
                .collect(),
            models: models(),
            keyring_available: secrets.is_persistent(),
        }
    }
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

impl From<&AiError> for ConnectionResult {
    fn from(e: &AiError) -> Self {
        match e {
            AiError::Offline => ConnectionResult::Offline,
            AiError::KeyMissing => ConnectionResult::KeyMissing,
            AiError::InvalidKey => ConnectionResult::InvalidKey,
            AiError::Quota { .. } => ConnectionResult::Quota,
            AiError::Timeout => ConnectionResult::Timeout,
            AiError::ModelNotFound => ConnectionResult::ModelNotFound,
            AiError::ModelLacksVision | AiError::BadResponse | AiError::Server => {
                ConnectionResult::ServerError
            }
        }
    }
}

/// `[ Kapcsolat tesztelése ]`: one tiny request (thinking LOW, no schema) to the tier's *configured* model only — no
/// failover, so the teacher learns whether exactly this provider/key/model works.
pub async fn test_connection(router: &crate::Router, tier: Tier) -> ConnectionResult {
    router.test_connection(tier).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryStore;

    #[test]
    fn defaults_follow_adr_009() {
        let s = AiSettings::default();
        assert_eq!(s.fast.model, "gemini-4-hydrogen");
        assert_eq!(s.reasoning.model, "gemini-4-hydrogen");
        assert_eq!((s.fast.timeout_secs, s.reasoning.timeout_secs), (60, 180));
        assert!(s.allow_fallback && !s.budget_mode);
        assert_eq!(
            s.effective_fallback(Tier::Reasoning).unwrap().model,
            "deepseek-v4-pro"
        );
        assert_eq!(s.effective_fallback(Tier::Fast).unwrap().model, "deepseek-flash");
        // Teacher moved Tier 2 to DeepSeek → the fallback becomes the Google primary.
        let mut moved = s.clone();
        moved.reasoning =
            TierConfig::from_default(default_for(Tier::Reasoning, Role::Fallback).unwrap(), 180);
        assert_eq!(
            moved.effective_fallback(Tier::Reasoning).unwrap().model,
            "gemini-4-hydrogen"
        );
    }

    #[test]
    fn settings_json_without_fallback_fields_still_parses() {
        let mut v = serde_json::to_value(AiSettings::default()).unwrap();
        assert!(v.get("fast_fallback").is_none());
        v.as_object_mut().unwrap().remove("reasoning_fallback");
        let back: AiSettings = serde_json::from_value(v).unwrap();
        assert_eq!(back, AiSettings::default());
    }

    #[test]
    fn view_reports_key_presence_only() {
        let store = MemoryStore::with_keys(&[(ProviderKind::Gemini, "secret-value")]);
        let view = AiSettingsView::build(AiSettings::default(), &store);
        assert!(!view.keyring_available);
        assert_eq!(view.keys.len(), 3);
        assert!(
            view.keys
                .iter()
                .any(|k| k.provider == ProviderKind::Gemini && k.configured)
        );
        assert!(!serde_json::to_string(&view).unwrap().contains("secret-value"));
        assert_eq!(view.models.len(), DEFAULT_MODELS.len());
    }
}
