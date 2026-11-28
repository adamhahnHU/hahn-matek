//! `hm-ai` — provider-agnostic dual-tier AI router (ADR-009, Phase 2).

use serde::{Deserialize, Serialize};

/// Workload tier (SPEC §5.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Fast & low-cost: Vision OCR, metadata tagging, diagram bounding boxes.
    Fast,
    /// Deep math reasoning: B Csoport mutation, Modellmegoldás, parity audit.
    Reasoning,
}

/// Wire protocol of a configured provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OpenAiCompatible,
    Anthropic,
    Gemini,
}

/// A default model choice; editable in Settings (ADR-009).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelDefault {
    pub tier: Tier,
    pub provider: ProviderKind,
    pub base_url: &'static str,
    pub model: &'static str,
}

/// Default model table (ADR-009). The first entry per tier is the primary.
pub const DEFAULT_MODELS: &[ModelDefault] = &[
    ModelDefault {
        tier: Tier::Fast,
        provider: ProviderKind::OpenAiCompatible,
        base_url: "https://api.deepseek.com",
        model: "deepseek-flash",
    },
    ModelDefault {
        tier: Tier::Fast,
        provider: ProviderKind::Gemini,
        base_url: "https://generativelanguage.googleapis.com",
        model: "gemini-3.5-flash-lite",
    },
    ModelDefault {
        tier: Tier::Reasoning,
        provider: ProviderKind::OpenAiCompatible,
        base_url: "https://api.deepseek.com",
        model: "deepseek-v4-pro",
    },
    ModelDefault {
        tier: Tier::Reasoning,
        provider: ProviderKind::Anthropic,
        base_url: "https://api.anthropic.com",
        model: "claude-sonnet-5-5",
    },
    ModelDefault {
        tier: Tier::Reasoning,
        provider: ProviderKind::Gemini,
        base_url: "https://generativelanguage.googleapis.com",
        model: "gemini-3.8-flash",
    },
];

/// Primary default for a tier.
pub fn primary_default(tier: Tier) -> &'static ModelDefault {
    DEFAULT_MODELS
        .iter()
        .find(|m| m.tier == tier)
        .unwrap_or(&DEFAULT_MODELS[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tier_has_a_primary_and_https_base_urls() {
        assert_eq!(primary_default(Tier::Fast).model, "deepseek-flash");
        assert_eq!(primary_default(Tier::Reasoning).model, "deepseek-v4-pro");
        assert!(DEFAULT_MODELS.iter().all(|m| m.base_url.starts_with("https://")));
    }
}
