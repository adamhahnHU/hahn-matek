//! `hm-math-core` — the single source of truth for mathematical rules in Hahn-Matek.
//!
//! * [`notation`]: Hungarian NAT 2020 notation normalizer & linter (SPEC §3.1, ADR-004).
//! * emitters: canonical LaTeX → Typst math, OMML, readable plain text (ADR-004 §5, ADR-008).
//! * [`doc`]: the rich-text content document (Tiptap JSON) with math nodes (ADR-015).
//! * [`verify`]: deterministic Group B ("B Csoport") sanity verifier (SPEC §5.6, ADR-007).
//!
//! No other crate and no UI component may re-implement these rules.

pub mod ast;
pub mod doc;
pub mod eval;
pub mod from_plain;
pub mod graph;
pub mod latex;
pub mod normalize;
pub mod notation;
pub mod omml;
pub mod parser;
pub mod plain;
pub mod poly;
pub mod solve;
pub mod stats;
pub mod symbols;
pub mod text;
pub mod typst;
pub mod verify;

pub use from_plain::from_plain_text;
pub use notation::{Normalized, NotationWarning, WarningCode};
pub use typst::typst_decimal;

/// Parses and normalizes a formula into the canonical AST (warnings discarded).
pub fn parse_normalized(latex: &str) -> ast::Row {
    let (row, mut w) = parser::parse(latex);
    normalize::normalize_row(row, &mut w)
}

/// Normalizes one formula (LaTeX subset) to canonical Hungarian form. Never fails: unknown commands are preserved
/// verbatim and reported as [`WarningCode::UnknownCommand`]. Idempotent.
pub fn normalize(latex: &str) -> Normalized {
    let (row, mut warnings) = parser::parse(latex);
    let row = normalize::normalize_row(row, &mut warnings);
    warnings.sort_by_key(|w| w.span);
    Normalized {
        latex: latex::emit(&row),
        warnings,
    }
}

/// Normalizes every `$…$` / `$$…$$` math segment inside Markdown-math prose and fixes unambiguous prose number
/// formats (`10cm` → `10 cm`). Returns the new text and the warnings (spans are byte ranges of the input text).
pub fn normalize_text(markdown_math: &str) -> (String, Vec<NotationWarning>) {
    text::normalize_text(markdown_math)
}

/// Canonical LaTeX → Typst math markup (without surrounding `$`). Hungarian forms survive: tight decimal comma,
/// upright `tg`/`ctg`, `arrow(v)` for vectors, semicolon separators. The input is normalized first, so even
/// non-canonical input comes out in Hungarian notation.
pub fn to_typst(latex: &str) -> String {
    typst::emit(&parse_normalized(latex))
}

/// Canonical LaTeX → OMML. `display = false` returns one `<m:oMath>…</m:oMath>` element (inline);
/// `display = true` wraps it in `<m:oMathPara>`. Namespace prefix `m:` (declared by the document writer).
pub fn to_omml(latex: &str, display: bool) -> String {
    omml::emit(&parse_normalized(latex), display)
}

/// Canonical LaTeX → readable Unicode text for search indexing, card previews and alt texts
/// (`\frac{1}{2}` → `1/2`, `x^2` → `x²`, `\operatorname{tg}` → `tg`, `3{,}5` → `3,5`, `\cdot` → `·`).
pub fn to_plain_text(latex: &str) -> String {
    plain::emit(&parse_normalized(latex))
}

/// Lowercases and strips diacritics (`Ő` → `o`, `ű` → `u`) — used for content fingerprints / dedup.
pub fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    use unicode_normalization::char::is_combining_mark;
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether two formulas are the same mathematics after normalization, ignoring presentation-only differences:
/// `\left`/`\right` sizing, redundant braces around a single atom, and the `\left\{ \begin{aligned}…\end{aligned}
/// \right.` spelling of a `cases` system. Intended for round-trip oracles (e.g. reading an exported `.docx` back).
pub fn same_math(a: &str, b: &str) -> bool {
    fn canon(row: ast::Row) -> ast::Row {
        use ast::{Delim, Kind, Node};
        let mut out = Vec::with_capacity(row.len());
        for node in row {
            let span = (0, 0);
            let kind = match node.kind {
                Kind::Fenced {
                    open: Delim::LBrace,
                    close: Delim::None,
                    body,
                    ..
                } if body.len() == 1
                    && matches!(&body[0].kind, Kind::Env { name, .. } if name == "aligned") =>
                {
                    match body.into_iter().next().map(|n| n.kind) {
                        Some(Kind::Env { spec, rows, .. }) => Kind::Env {
                            name: "cases".into(),
                            spec,
                            rows: rows
                                .into_iter()
                                .map(|r| r.into_iter().map(canon).collect())
                                .collect(),
                        },
                        _ => Kind::Group(Vec::new()),
                    }
                }
                Kind::Fenced {
                    open, close, body, ..
                } => Kind::Fenced {
                    open,
                    close,
                    body: canon(body),
                    sized: false,
                },
                Kind::Group(body) if body.len() == 1 => {
                    out.extend(canon(body));
                    continue;
                }
                Kind::Group(body) => Kind::Group(canon(body)),
                Kind::Frac { num, den, .. } => Kind::Frac {
                    num: canon(num),
                    den: canon(den),
                    style: ast::FracStyle::Normal,
                },
                Kind::Sqrt { index, body } => Kind::Sqrt {
                    index: index.map(canon),
                    body: canon(body),
                },
                Kind::Scripts { base, sub, sup } => {
                    let mut b = canon(vec![*base]);
                    let base = if b.len() == 1 {
                        b.remove(0)
                    } else {
                        Node::new(Kind::Group(b), span)
                    };
                    Kind::Scripts {
                        base: Box::new(base),
                        sub: sub.map(canon),
                        sup: sup.map(canon),
                    }
                }
                Kind::Accent { kind, body } => Kind::Accent {
                    kind: match kind {
                        ast::AccentKind::OverRightArrow => ast::AccentKind::Vec,
                        k => k,
                    },
                    body: canon(body),
                },
                Kind::Style { font, body } => Kind::Style {
                    font,
                    body: canon(body),
                },
                Kind::Env { name, spec, rows } => Kind::Env {
                    name,
                    spec,
                    rows: rows
                        .into_iter()
                        .map(|r| r.into_iter().map(canon).collect())
                        .collect(),
                },
                Kind::Space(_) | Kind::Modifier(_) => continue,
                other => other,
            };
            out.push(Node::new(kind, span));
        }
        out
    }
    let ca = latex::emit(&canon(parse_normalized(a)));
    let cb = latex::emit(&canon(parse_normalized(b)));
    ca == cb
}
