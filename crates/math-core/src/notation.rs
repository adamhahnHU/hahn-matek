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
    /// `\div` → `:`, simple `a/b` → `\frac{a}{b}`
    DivisionSign,
    /// function names written as plain letters (`sin x`) → upright `\sin x`
    FunctionName,
    /// unbalanced braces / incomplete constructs; repaired or preserved verbatim
    Malformed,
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

impl WarningCode {
    /// Teacher-facing Hungarian explanation (no technical jargon).
    pub fn message_hu(&self) -> &'static str {
        match self {
            WarningCode::DecimalPeriod => "Tizedespont helyett tizedesvesszőt használunk (például 3,5).",
            WarningCode::EnglishTrigName => "A tangens és a kotangens magyar jelölése tg, illetve ctg.",
            WarningCode::MultiplicationSign => "A szorzás jele a középre emelt pont (·).",
            WarningCode::CommaSeparator => {
                "Koordinátákban, intervallumokban és felsorolt halmazokban pontosvessző választja el az elemeket."
            }
            WarningCode::AsciiRelation => "A relációjelet szabványos alakra javítottuk (≤, ≥, ≠, ±).",
            WarningCode::BoldVector => "A vektort nyíllal jelöljük, nem félkövér betűvel.",
            WarningCode::PlainNumberSet => "A számhalmazokat kettős szárú betűvel jelöljük (ℕ, ℤ, ℚ, ℝ).",
            WarningCode::UnspacedUnit => {
                "A mértékegységet szóközzel választjuk el a számtól (például 10 cm)."
            }
            WarningCode::UnknownCommand => {
                "A képletben ismeretlen jelölés szerepel; változatlanul hagytuk, kérjük, ellenőrizze."
            }
            WarningCode::Ambiguous => {
                "Nem egyértelmű, hogyan kell érteni a képlet egy részét (például vessző vagy tizedesvessző); \
                 változatlanul hagytuk, kérjük, ellenőrizze."
            }
            WarningCode::DivisionSign => "Az osztást kettősponttal vagy közönséges törttel jelöljük.",
            WarningCode::FunctionName => "A függvények nevét álló betűkkel írjuk (például sin, log).",
            WarningCode::Malformed => "A képlet hiányos vagy hibásan zárójelezett; kérjük, ellenőrizze.",
        }
    }
}

impl NotationWarning {
    pub fn new(code: WarningCode, span: (usize, usize)) -> Self {
        let message_hu = code.message_hu().to_string();
        Self {
            code,
            span,
            message_hu,
        }
    }

    /// Shifts the span by `offset` bytes (used when a formula is embedded in a longer text).
    pub fn shifted(mut self, offset: usize) -> Self {
        self.span = (self.span.0 + offset, self.span.1 + offset);
        self
    }
}
