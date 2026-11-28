//! Accent-insensitive search query building (ADR-005).

/// Turns free teacher input into a safe FTS5 MATCH expression with prefix matching.
///
/// Every token is quoted (so FTS5 operators typed by accident are inert) and gets a `*` suffix,
/// so `terfog` finds `térfogat`. Diacritic folding happens in the tokenizer (`remove_diacritics 2`).
/// Returns `None` when the input contains no searchable characters.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::fts_query;

    #[test]
    fn builds_prefix_query_and_neutralizes_operators() {
        assert_eq!(
            fts_query("másodfokú egyenlet").as_deref(),
            Some("\"másodfokú\"* \"egyenlet\"*")
        );
        assert_eq!(
            fts_query("NOT \"x\" OR (y)").as_deref(),
            Some("\"NOT\"* \"x\"* \"OR\"* \"y\"*")
        );
        assert_eq!(fts_query("  ;; ").as_deref(), None);
    }
}
