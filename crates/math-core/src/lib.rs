//! `hm-math-core` — the single source of truth for mathematical rules in Hahn-Matek.
//!
//! * [`notation`]: Hungarian NAT 2020 notation normalizer & linter (SPEC §3.1, ADR-004).
//! * emitters: canonical LaTeX → Typst math, OMML, readable plain text (ADR-004 §5, ADR-008).
//! * [`doc`]: the rich-text content document (Tiptap JSON) with math nodes (ADR-015).
//! * [`verify`]: deterministic Group B ("B Csoport") sanity verifier (SPEC §5.6, ADR-007).
//!
//! No other crate and no UI component may re-implement these rules.

pub mod doc;
pub mod notation;
pub mod verify;

pub use notation::{Normalized, NotationWarning, WarningCode};

/// Normalizes one formula (LaTeX subset) to canonical Hungarian form. Never fails: unknown commands are preserved
/// verbatim and reported as [`WarningCode::UnknownCommand`]. Idempotent.
pub fn normalize(latex: &str) -> Normalized {
    // CONTRACT STUB — implemented by the math-core workstream.
    Normalized {
        latex: latex.to_string(),
        warnings: Vec::new(),
    }
}

/// Normalizes every `$…$` / `$$…$$` math segment inside Markdown-math prose and fixes unambiguous prose number
/// formats (`10cm` → `10 cm`). Returns the new text and the warnings.
pub fn normalize_text(markdown_math: &str) -> (String, Vec<NotationWarning>) {
    (markdown_math.to_string(), Vec::new()) // CONTRACT STUB
}

/// Canonical LaTeX → Typst math markup (without surrounding `$`). Hungarian forms survive: tight decimal comma,
/// upright `tg`/`ctg`, `arrow(v)` for vectors, semicolon separators.
pub fn to_typst(latex: &str) -> String {
    latex.to_string() // CONTRACT STUB
}

/// Canonical LaTeX → OMML. `display = false` returns one `<m:oMath>…</m:oMath>` element (inline);
/// `display = true` wraps it in `<m:oMathPara>`. Namespace prefix `m:` (declared by the document writer).
pub fn to_omml(latex: &str, display: bool) -> String {
    let _ = display;
    format!("<m:oMath><m:r><m:t>{latex}</m:t></m:r></m:oMath>") // CONTRACT STUB (unescaped!)
}

/// Canonical LaTeX → readable Unicode text for search indexing, card previews and alt texts
/// (`\frac{1}{2}` → `1/2`, `x^2` → `x²`, `\operatorname{tg}` → `tg`, `3{,}5` → `3,5`, `\cdot` → `·`).
pub fn to_plain_text(latex: &str) -> String {
    latex.to_string() // CONTRACT STUB
}

/// Lowercases and strips diacritics (`Ő` → `o`, `ű` → `u`) — used for content fingerprints / dedup.
pub fn fold(text: &str) -> String {
    text.to_lowercase() // CONTRACT STUB
}
