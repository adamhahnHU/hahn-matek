//! Deterministic Group B sanity verifier (ADR-007). Phase 2 adds the family verifiers.

use serde::{Deserialize, Serialize};

/// Outcome of verifying one mutated problem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    Pass,
    Fail { reasons: Vec<FailReason> },
}

impl Verdict {
    pub fn is_pass(&self) -> bool {
        matches!(self, Verdict::Pass)
    }
}

/// One concrete reason a mutation was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailReason {
    /// Stable machine code, e.g. `triangle_inequality`, `zero_denominator`, `non_integer_root`.
    pub code: String,
    /// Precise sentence fed back to the Tier 2 model on retry.
    pub detail_en: String,
    /// Sentence shown on the amber "Kézi ellenőrzés javasolt" badge.
    pub detail_hu: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_serializes_with_tag() {
        let v = Verdict::Fail {
            reasons: vec![FailReason {
                code: "triangle_inequality".into(),
                detail_en: "a + b must be greater than c (2 + 3 <= 9)".into(),
                detail_hu: "A háromszög-egyenlőtlenség nem teljesül (2 + 3 ≤ 9).".into(),
            }],
        };
        let json = serde_json::to_string(&v).unwrap();
        assert!(json.starts_with(r#"{"verdict":"fail""#), "{json}");
        assert!(!v.is_pass());
        assert!(Verdict::Pass.is_pass());
    }
}
