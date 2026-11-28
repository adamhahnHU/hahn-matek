//! Hungarian math notation normalizer & linter (ADR-004).
//!
//! Public vocabulary of the normalizer; the parser, AST passes and emitters live in sibling modules.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What a normalization pass changed or could not decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WarningCode {
    /// `3.5` → `3{,}5`
    DecimalPeriod,
    /// `\tan` / `\cot` → `\operatorname{tg}` / `\operatorname{ctg}`
    EnglishTrigName,
    /// `*` / `\times` → `\cdot` in scalar context
    MultiplicationSign,
    /// `(2{,}5, -1)` → `(2{,}5; -1)`, `[1, 4]` → `[1; 4]`
    CommaSeparator,
    /// `<=`, `>=`, `!=`, `+-` → `\le`, `\ge`, `\neq`, `\pm`
    AsciiRelation,
    /// `\mathbf{v}` → `\vec{v}`
    BoldVector,
    /// plain `N Z Q R` → `\mathbb{…}`
    PlainNumberSet,
    /// `10cm` → `10\text{ cm}`
    UnspacedUnit,
    /// A command outside the supported subset; preserved verbatim.
    UnknownCommand,
    /// The normalizer could not decide safely (e.g. ambiguous comma); left untouched.
    Ambiguous,
}

/// A linter finding, carried to the inbox review UI and the Group B gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NotationWarning {
    pub code: WarningCode,
    /// Byte range in the *input* string.
    #[ts(type = "[number, number]")]
    pub span: (usize, usize),
    /// Teacher-facing explanation in Hungarian (never mentions LaTeX).
    pub message_hu: String,
}

/// Result of normalizing one formula.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Normalized {
    /// Canonical normalized LaTeX (idempotent: normalizing it again yields the same string).
    pub latex: String,
    pub warnings: Vec<NotationWarning>,
}
