//! SPEC §10.1 gate 1 — Hungarian Notation Suite (ADR-004).
//! Normalizer cases, the tricky matrix through every emitter (Typst, OMML, plain text), idempotence.
#![allow(clippy::unwrap_used)]

use hm_math_core::{WarningCode, normalize, to_omml, to_plain_text, to_typst};
use proptest::prelude::*;

fn norm(s: &str) -> String {
    normalize(s).latex
}

#[test]
fn gate1_hungarian_notation_suite() {
    let cases = [
        ("3.5", "3{,}5"),
        ("\\tan(x)", "\\operatorname{tg}(x)"),
        ("\\cot(x)", "\\operatorname{ctg}(x)"),
        ("a*b", "a \\cdot b"),
        ("3 \\times 4", "3 \\cdot 4"),
        ("(2.5, -1)", "(2{,}5; -1)"),
        ("[1, 4]", "[1; 4]"),
        ("\\vec{v}", "\\vec{v}"),
        ("\\overrightarrow{AB}", "\\overrightarrow{AB}"),
        ("\\mathbf{v}", "\\vec{v}"),
    ];
    for (input, expected) in cases {
        assert_eq!(norm(input), expected, "input {input:?}");
    }
}

#[test]
fn gate1_reports_warnings() {
    let codes = |s: &str| {
        normalize(s)
            .warnings
            .into_iter()
            .map(|w| w.code)
            .collect::<Vec<_>>()
    };
    assert!(codes("3.5").contains(&WarningCode::DecimalPeriod));
    assert!(codes("\\tan x").contains(&WarningCode::EnglishTrigName));
    assert!(codes("a*b").contains(&WarningCode::MultiplicationSign));
    assert!(codes("[1, 4]").contains(&WarningCode::CommaSeparator));
    assert!(codes("\\mathbf{v}").contains(&WarningCode::BoldVector));
    assert!(
        codes("3{,}5 \\cdot 2").is_empty(),
        "canonical input must not warn"
    );
}

/// (input, expected normalized LaTeX, Typst needle, OMML needle, plain-text needle)
type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

const MATRIX: &[Row] = &[
    ("-0.25", "-0{,}25", "0,25", "0,25", "−0,25"),
    (
        "\\tg x + \\ctg x",
        "\\operatorname{tg} x + \\operatorname{ctg} x",
        "op(\"tg\")",
        "<m:t>ctg</m:t>",
        "tg x + ctg x",
    ),
    (
        "\\overrightarrow{AB}",
        "\\overrightarrow{AB}",
        "arrow(",
        "<m:acc>",
        "AB",
    ),
    ("\\vec{v}", "\\vec{v}", "arrow(v)", "<m:acc>", "v"),
    ("\\sqrt[3]{x}", "\\sqrt[3]{x}", "root(3, x)", "<m:deg>", "x"),
    (
        "\\begin{cases} x+y=3 \\\\ x-y=1 \\end{cases}",
        "\\begin{cases} x + y = 3 \\\\ x - y = 1 \\end{cases}",
        "cases(",
        "<m:eqArr>",
        "x + y = 3",
    ),
    (
        "P(2.5, -1)",
        "P(2{,}5; -1)",
        "\"2,5\"",
        "<m:t>;</m:t>",
        "P(2,5; −1)",
    ),
    ("]a, b[", "]a; b[", "\\]", "<m:begChr m:val=\"]\"/>", "]a; b["),
    ("30^\\circ", "30^\\circ", "degree", "<m:sSup>", "30°"),
    ("10 \\text{ cm}", "10\\text{ cm}", "\" cm\"", "<m:nor/>", "10 cm"),
];

#[test]
fn gate1_tricky_matrix_normalizes() {
    for (input, expected, ..) in MATRIX {
        let got = norm(input);
        assert_eq!(&got, expected, "input {input:?}");
        // idempotence on every row, on both the raw input and the canonical form
        assert_eq!(norm(&got), got, "not idempotent for {input:?}");
        // no English trig names or decimal points survive
        assert!(!got.contains("\\tan") && !got.contains("\\cot") && !got.contains("\\tg "));
    }
}

#[test]
fn gate1_tricky_matrix_survives_every_emitter() {
    for (input, _, typst, omml, plain) in MATRIX {
        let t = to_typst(input);
        assert!(t.contains(typst), "typst for {input:?}: {t:?} lacks {typst:?}");
        for display in [false, true] {
            let o = to_omml(input, display);
            assert!(o.contains(omml), "omml for {input:?}: lacks {omml:?}");
            assert!(
                o.starts_with(if display { "<m:oMathPara>" } else { "<m:oMath>" }),
                "{o}"
            );
            assert_eq!(o.matches("<m:oMath>").count(), o.matches("</m:oMath>").count());
        }
        let p = to_plain_text(input);
        assert!(p.contains(plain), "plain for {input:?}: {p:?} lacks {plain:?}");
        // emitters work on canonical input exactly as on raw input
        let canon = norm(input);
        assert_eq!(to_typst(&canon), t);
        assert_eq!(to_plain_text(&canon), p);
    }
}

#[test]
fn gate1_no_period_decimal_or_ascii_comma_in_any_emitter() {
    for input in ["3.5", "(2.5, -1)", "[1, 4]", "P(2.5, -1)"] {
        assert!(!to_typst(input).contains("3.5") && !to_typst(input).contains("2.5"));
        assert!(!to_plain_text(input).contains('.'), "{input}");
        assert!(!to_omml(input, false).contains("2.5"));
    }
    assert!(to_typst("(2.5, -1)").contains(r"\;"));
}

#[test]
fn gate1_unknown_commands_are_preserved_not_dropped() {
    let n = normalize("\\foo{x} + 1");
    assert!(n.latex.contains("\\foo"), "{}", n.latex);
    assert!(n.warnings.iter().any(|w| w.code == WarningCode::UnknownCommand));
    // emitters must not panic on it
    let _ = (
        to_typst("\\foo{x}"),
        to_omml("\\foo{x}", false),
        to_plain_text("\\foo{x}"),
    );
}

#[test]
fn gate1_emitters_never_panic_on_hostile_input() {
    for input in [
        "",
        "{",
        "}",
        "\\",
        "\\frac",
        "\\frac{1}",
        "^",
        "_",
        "x^",
        "\\begin{cases}",
        "\\end{cases}",
        "\\left(",
        "\\right)",
        "\\sqrt[",
        "$",
        "%",
        "\\\\",
        "a & b",
        "\\text{",
        "((((",
        "1,,2",
        ";;",
        "\u{0}",
        "árvíztűrő",
        "\\vec",
        "\\operatorname{",
    ] {
        let n = normalize(input);
        assert_eq!(norm(&n.latex), n.latex, "idempotence on {input:?}");
        let _ = (
            to_typst(input),
            to_omml(input, false),
            to_omml(input, true),
            to_plain_text(input),
        );
    }
}

fn atom() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("3.5".to_string()),
        Just("-0.25".to_string()),
        Just("\\tan x".to_string()),
        Just("\\cot(x)".to_string()),
        Just("\\tg x".to_string()),
        Just("a*b".to_string()),
        Just("2 \\times 3".to_string()),
        Just("(2.5, -1)".to_string()),
        Just("[1, 4]".to_string()),
        Just("]a, b[".to_string()),
        Just("P(2.5, -1)".to_string()),
        Just("\\vec{v}".to_string()),
        Just("\\overrightarrow{AB}".to_string()),
        Just("\\sqrt[3]{x}".to_string()),
        Just("\\frac{1}{2}".to_string()),
        Just("x^2".to_string()),
        Just("30^\\circ".to_string()),
        Just("10 \\text{ cm}".to_string()),
        Just("\\begin{cases} x+y=3 \\\\ x-y=1 \\end{cases}".to_string()),
        Just("x <= 3".to_string()),
        Just("\\mathbb{R}".to_string()),
        "[a-z0-9 +=,.;()\\[\\]{}^_*/-]{0,12}",
    ]
}

proptest! {
    #[test]
    fn prop_normalize_is_idempotent(parts in proptest::collection::vec(atom(), 1..5), sep in prop::sample::select(vec![" ", " + ", " = ", ", "])) {
        let input = parts.join(sep);
        let once = norm(&input);
        prop_assert_eq!(norm(&once), once);
    }

    #[test]
    fn prop_emitters_never_panic(input in ".{0,60}") {
        let n = normalize(&input);
        prop_assert_eq!(norm(&n.latex), n.latex);
        let _ = (to_typst(&input), to_omml(&input, false), to_omml(&input, true), to_plain_text(&input));
    }

    #[test]
    fn prop_decimal_comma_is_tight(int in 0u32..1000, frac in 1u32..1000) {
        let n = norm(&format!("{int}.{frac}"));
        prop_assert_eq!(n, format!("{int}{{,}}{frac}"));
    }
}
