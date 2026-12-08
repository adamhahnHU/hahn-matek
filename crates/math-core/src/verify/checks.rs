//! General recomputation channel (ADR-017): the model backs its variant with explicit **numeric checks** — relations
//! between concrete numbers such as `\sqrt{50^2-14^2}=48`, `\frac{11 \cdot 8}{2}=44` or the final answer substituted
//! back into the condition `2 \cdot 3^2 - 5 \cdot 3 - 3 = 0` — and lists its **final answers**. Every check is
//! recomputed here with exact arithmetic (`BigRational`; `f64` only where the value is transcendental/irrational, with
//! explicit tolerances); the model's claim is never trusted.
//!
//! * A check is a chain `e1 R1 e2 R2 e3 …` with `R ∈ {=, <, >, \le, \ge, \neq, \approx}` and no unknowns.
//!   `=` is exact for rational values (relative `1e-9` once a side is irrational); `\approx` accepts the rounding of a
//!   decimal literal side (`\sqrt{75} \approx 8{,}66` → ±0,005), otherwise relative `1e-3`.
//! * A final answer with a numeric value is **covered** when a true check computes it: one link of a chain evaluates
//!   to the value and another link of the same chain is a computation (not a bare number); or a true check tagged with
//!   the answer's label contains the value as a substituted number. A non-numeric answer (e.g. „nincs valós
//!   megoldás”) is covered by a true check tagged with its label (`-4 < 0` for a negative discriminant).

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use super::FailReason;
use super::util::{fmt_hu, fmt_value, parse_num_ext, reason};
use crate::ast::{Kind, Node};
use crate::eval::{Env, EvalError, Value, eval, expr_from_row};

/// One recomputable relation (canonical LaTeX, concrete numbers only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NumericCheck {
    pub relation: String,
    /// Label of the final answer this check backs (`a`, `b`, `x`), empty for an intermediate step.
    #[serde(default)]
    pub answer: String,
}

/// One final answer of the variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FinalAnswer {
    /// Sub-part / quantity label (`a`, `b)`, `x`, `fiúk`).
    pub label: String,
    /// The value as LaTeX (`48`, `\frac{5}{36}`, `5\sqrt{3}`, `x = 3`); empty when the answer is not a number.
    pub value: String,
}

/// Result of [`evaluate_checks`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CheckReport {
    /// False / unparsable / non-numeric checks (retryable failures).
    pub hard: Vec<FailReason>,
    /// Missing evidence: answers no true check backs, or no final answers at all.
    pub coverage: Vec<FailReason>,
    /// Number of checks that recomputed true.
    pub passed: usize,
}

/// Reason codes that only mean "not enough evidence" (never "wrong").
pub const COVERAGE_CODES: &[&str] = &["answer_unchecked", "no_final_answers"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rel {
    Eq,
    Approx,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
}

fn rel_of(kind: &Kind) -> Option<Rel> {
    match kind {
        Kind::Op('=') => Some(Rel::Eq),
        Kind::Op('<') => Some(Rel::Lt),
        Kind::Op('>') => Some(Rel::Gt),
        Kind::Symbol(s) => match s.as_str() {
            "le" | "leq" | "leqslant" => Some(Rel::Le),
            "ge" | "geq" | "geqslant" => Some(Rel::Ge),
            "neq" | "ne" => Some(Rel::Neq),
            "approx" | "simeq" | "thickapprox" => Some(Rel::Approx),
            _ => None,
        },
        _ => None,
    }
}

/// One link of a chain: its value, whether it is a bare literal, and its rounding tolerance when it is a decimal.
struct Link {
    value: Value,
    literal: bool,
    tol: f64,
    latex: String,
}

fn is_literal(row: &[Node]) -> bool {
    let nodes: Vec<&Node> = row.iter().filter(|n| !n.kind.is_transparent()).collect();
    match nodes.as_slice() {
        [n] => matches!(n.kind, Kind::Number(_)),
        [sign, n] => matches!(sign.kind, Kind::Op('-') | Kind::Op('+')) && matches!(n.kind, Kind::Number(_)),
        _ => false,
    }
}

/// Merges `24\,000` / `24 000`-style thousands groups into one number literal before evaluation.
fn merge_thousands(row: &[Node]) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(row.len());
    let mut i = 0;
    while i < row.len() {
        let node = &row[i];
        if let Kind::Number(lit) = &node.kind
            && lit.frac.is_none()
        {
            let mut lit = lit.clone();
            let mut end = node.span.1;
            let mut j = i + 1;
            loop {
                let mut k = j;
                let mut saw_space = false;
                while k < row.len() && matches!(row[k].kind, Kind::Space(_)) {
                    saw_space = true;
                    k += 1;
                }
                // Plain spaces leave no node, only a gap in the source spans (`24 000`).
                let gap = row.get(k).is_some_and(|n| n.span.0 > end);
                match row.get(k).map(|n| &n.kind) {
                    Some(Kind::Number(next))
                        if (saw_space || gap)
                            && next.int.len() == 3
                            && next.int.chars().all(|c| c.is_ascii_digit()) =>
                    {
                        end = row[k].span.1;
                        lit.int.push_str(&next.int);
                        lit.frac = next.frac.clone();
                        lit.sep = next.sep;
                        j = k + 1;
                        if lit.frac.is_some() {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            out.push(Node::new(Kind::Number(lit), node.span));
            i = j;
            continue;
        }
        out.push(node.clone());
        i += 1;
    }
    out
}

/// Splits a check into links and relations; `Err` with an English explanation.
fn parse_chain(latex: &str) -> Result<(Vec<Link>, Vec<Rel>), String> {
    let row = merge_thousands(&crate::parse_normalized(latex));
    let mut segments: Vec<Vec<Node>> = vec![Vec::new()];
    let mut rels = Vec::new();
    for n in row {
        if let Some(r) = rel_of(&n.kind) {
            rels.push(r);
            segments.push(Vec::new());
        } else if let Some(last) = segments.last_mut() {
            last.push(n);
        }
    }
    if rels.is_empty() {
        return Err("it contains no relation sign (=, <, >, \\le, \\ge, \\neq, \\approx)".into());
    }
    let mut links = Vec::with_capacity(segments.len());
    for seg in &segments {
        if seg.iter().all(|n| n.kind.is_transparent()) {
            return Err("a side of a relation is empty".into());
        }
        let expr = expr_from_row(seg).map_err(|e| format!("a side cannot be read ({e})"))?;
        let value = match eval(&expr, &Env::new()) {
            Ok(v) => v,
            Err(EvalError::UnknownVariable(v)) => {
                return Err(format!(
                    "it contains the unknown `{v}`; a check must use concrete numbers only (substitute the values)"
                ));
            }
            Err(e) => return Err(format!("a side cannot be evaluated ({e})")),
        };
        let seg_latex = crate::latex::emit(seg);
        let literal = is_literal(seg);
        let tol = if literal {
            parse_num_ext(&Json::String(seg_latex.clone()), false).map_or(0.0, |n| n.tol)
        } else {
            0.0
        };
        links.push(Link {
            value,
            literal,
            tol,
            latex: seg_latex,
        });
    }
    Ok((links, rels))
}

fn holds(a: &Link, rel: Rel, b: &Link) -> bool {
    let (x, y) = (a.value.to_f64(), b.value.to_f64());
    let scale = x.abs().max(y.abs()).max(1.0);
    match rel {
        Rel::Eq => a.value.approx_eq(&b.value),
        Rel::Neq => !a.value.approx_eq(&b.value),
        Rel::Approx => {
            let tol = a.tol.max(b.tol);
            if tol > 0.0 {
                (x - y).abs() <= tol + 1e-9 * scale
            } else {
                (x - y).abs() <= 1e-3 * scale
            }
        }
        Rel::Lt | Rel::Le | Rel::Gt | Rel::Ge => {
            let ord = match (&a.value, &b.value) {
                (Value::Exact(p), Value::Exact(q)) => p.cmp(q),
                _ => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
            };
            match rel {
                Rel::Lt => ord.is_lt(),
                Rel::Le => ord.is_le(),
                Rel::Gt => ord.is_gt(),
                _ => ord.is_ge(),
            }
        }
    }
}

fn rel_text(r: Rel) -> &'static str {
    match r {
        Rel::Eq => "=",
        Rel::Approx => "\\approx",
        Rel::Neq => "\\neq",
        Rel::Lt => "<",
        Rel::Le => "\\le",
        Rel::Gt => ">",
        Rel::Ge => "\\ge",
    }
}

fn norm_label(s: &str) -> String {
    s.trim()
        .trim_end_matches(')')
        .trim_end_matches('.')
        .trim()
        .to_lowercase()
}

/// The numeric value of a final answer (`x = 3` → 3; `48\text{ cm}` → 48), with its rounding tolerance.
fn answer_value(latex: &str) -> Option<(Value, f64)> {
    let t = latex.trim().trim_matches('$').trim();
    if t.is_empty() {
        return None;
    }
    // Take the right-most side of `x = 3` / `x_1 \approx 2{,}41` / `f(-1) = 7` (the left side may hold letters).
    if let Ok((links, _)) = parse_chain(t) {
        return links.last().map(|l| (l.value.clone(), l.tol));
    }
    let last_rel = ["=", "\\approx"]
        .iter()
        .filter_map(|r| t.rfind(r).map(|i| i + r.len()))
        .max();
    if let Some(i) = last_rel
        && i < t.len()
    {
        return answer_value(&t[i..]);
    }
    // A plain expression (`20\,400`, `5\sqrt{3}`, `44\text{ cm}^2`), thousands groups merged first.
    let row = merge_thousands(&crate::parse_normalized(t));
    if let Ok(expr) = expr_from_row(&row)
        && let Ok(value) = eval(&expr, &Env::new())
    {
        let tol = if is_literal(&row) {
            parse_num_ext(&Json::String(crate::latex::emit(&row)), false).map_or(0.0, |n| n.tol)
        } else {
            0.0
        };
        return Some((value, tol));
    }
    // Percentages and other literal forms.
    parse_num_ext(&Json::String(t.to_string()), true).map(|n| (n.v, n.tol))
}

fn equals_with_tol(v: &Value, target: &Value, tol: f64) -> bool {
    if v.approx_eq(target) {
        return true;
    }
    let (a, b) = (v.to_f64(), target.to_f64());
    tol > 0.0 && (a - b).abs() <= tol + 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Number literals (and simple signed literals) appearing anywhere in a check, as exact values.
fn literals(latex: &str) -> Vec<Value> {
    fn walk(row: &[Node], neg_next: bool, out: &mut Vec<Value>) {
        let mut neg = neg_next;
        for n in row {
            match &n.kind {
                Kind::Op('-') => {
                    neg = true;
                    continue;
                }
                Kind::Number(_) => {
                    let s = crate::latex::emit(std::slice::from_ref(n));
                    if let Some(num) = parse_num_ext(&Json::String(s), false) {
                        out.push(num.v.clone());
                        if neg && let Ok(v) = crate::eval::sub_value(&Value::int(0), &num.v) {
                            out.push(v);
                        }
                    }
                }
                Kind::Frac { num, den, .. } => {
                    let s = crate::latex::emit(std::slice::from_ref(n));
                    if let Some(v) = parse_num_ext(&Json::String(s), false) {
                        out.push(v.v);
                    }
                    walk(num, false, out);
                    walk(den, false, out);
                }
                Kind::Group(r) | Kind::Fenced { body: r, .. } => walk(r, false, out),
                Kind::Scripts { base, sub, sup } => {
                    walk(std::slice::from_ref(base), false, out);
                    for r in [sub, sup].into_iter().flatten() {
                        walk(r, false, out);
                    }
                }
                Kind::Sqrt { body, .. } => walk(body, false, out),
                _ => {}
            }
            neg = false;
        }
    }
    let row = merge_thousands(&crate::parse_normalized(latex));
    let mut out = Vec::new();
    walk(&row, false, &mut out);
    out
}

/// Splits at `;` outside any bracket/brace (`P(2; 3)` and `[1; 4]` stay whole). Empty input → one empty part.
fn split_top_level(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
        if c == ';' && depth <= 0 {
            parts.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    parts.push(cur);
    let parts: Vec<String> = parts
        .into_iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        vec![String::new()]
    } else {
        parts
    }
}

/// Recomputes every check and decides which final answers are backed by a true computation.
pub fn evaluate_checks(checks: &[NumericCheck], answers: &[FinalAnswer]) -> CheckReport {
    evaluate_checks_with(checks, answers, &[])
}

/// [`evaluate_checks`] where `recomputed` are values a family verifier has already recomputed and accepted (e.g. the
/// median and modes of `statistics_dataset`): a final answer equal to one of them counts as covered.
pub fn evaluate_checks_with(
    checks: &[NumericCheck],
    answers: &[FinalAnswer],
    recomputed: &[Value],
) -> CheckReport {
    // Models sometimes pack several relations / values into one string: `f(0) = 5; f(1) = 3`.
    let checks: Vec<NumericCheck> = checks
        .iter()
        .flat_map(|c| {
            split_top_level(&c.relation)
                .into_iter()
                .map(|r| NumericCheck {
                    relation: r,
                    answer: c.answer.clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let answers: Vec<FinalAnswer> = answers
        .iter()
        .flat_map(|a| {
            split_top_level(&a.value)
                .into_iter()
                .map(|v| FinalAnswer {
                    label: a.label.clone(),
                    value: v,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let (checks, answers) = (checks.as_slice(), answers.as_slice());
    let mut report = CheckReport::default();
    // (normalized answer tag, links, source) of the true checks
    let mut true_checks: Vec<(String, Vec<Link>, String)> = Vec::new();
    for c in checks {
        let rel_src = c.relation.trim().trim_matches('$').trim();
        match parse_chain(rel_src) {
            Err(why) => report.hard.push(reason(
                "check_unreadable",
                format!("check `{rel_src}` cannot be recomputed: {why}"),
                "Az egyik ellenőrző számítást nem sikerült géppel újraszámolni.",
            )),
            Ok((links, rels)) => {
                let mut ok = true;
                for (k, rel) in rels.iter().enumerate() {
                    let (a, b) = (&links[k], &links[k + 1]);
                    if !holds(a, *rel, b) {
                        ok = false;
                        report.hard.push(reason(
                            "check_false",
                            format!(
                                "check `{rel_src}` is FALSE: `{}` evaluates to {} but `{}` evaluates to {}, so the \
                                 relation {} does not hold — recompute the numbers of the variant",
                                a.latex,
                                fmt_value(&a.value),
                                b.latex,
                                fmt_value(&b.value),
                                rel_text(*rel)
                            ),
                            format!(
                                "A változat egyik részszámítása hibás: a gépi újraszámolás szerint {} és {} nem \
                                 egyezik.",
                                fmt_hu(&a.value),
                                fmt_hu(&b.value)
                            ),
                        ));
                        break;
                    }
                }
                if ok {
                    report.passed += 1;
                    true_checks.push((norm_label(&c.answer), links, rel_src.to_string()));
                }
            }
        }
    }
    if answers.is_empty() {
        report.coverage.push(reason(
            "no_final_answers",
            "final_answers is empty: list every final answer of the variant (one entry per sub-part/quantity)",
            "A változat végeredményei nem kerültek felsorolásra, kézi ellenőrzés javasolt.",
        ));
        return report;
    }
    let mut uncovered: Vec<String> = Vec::new();
    for ans in answers {
        let label = norm_label(&ans.label);
        let tagged = || true_checks.iter().filter(|(t, _, _)| *t == label);
        let covered = match answer_value(&ans.value) {
            None => tagged().next().is_some(),
            Some((v, tol)) => {
                let computed = true_checks.iter().any(|(_, links, _)| {
                    links
                        .iter()
                        .any(|l| equals_with_tol(&l.value, &v, tol.max(l.tol)))
                        && links.iter().any(|l| !l.literal)
                });
                let substituted = tagged().any(|(_, links, src)| {
                    links.iter().any(|l| !l.literal)
                        && literals(src).iter().any(|lit| equals_with_tol(lit, &v, tol))
                });
                let by_family = recomputed.iter().any(|r| equals_with_tol(r, &v, tol));
                computed || substituted || by_family
            }
        };
        if !covered {
            uncovered.push(if ans.value.trim().is_empty() {
                format!("`{}` (non-numeric)", ans.label)
            } else {
                format!("`{}` = {}", ans.label, ans.value)
            });
        }
    }
    if !uncovered.is_empty() {
        report.coverage.push(reason(
            "answer_unchecked",
            format!(
                "these final answers are not backed by any TRUE check that computes them from the given numbers: {}. \
                 Add a check per answer whose one side is the computation from the data and whose other side is the \
                 answer (e.g. `\\frac{{6 \\cdot 8}}{{2}} = 24`), or the answer substituted into the condition with \
                 `answer` set to its label",
                uncovered.join(", ")
            ),
            "Nem minden végeredményt sikerült géppel újraszámolni, kézi ellenőrzés javasolt.",
        ));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chk(r: &str, a: &str) -> NumericCheck {
        NumericCheck {
            relation: r.into(),
            answer: a.into(),
        }
    }

    fn ans(l: &str, v: &str) -> FinalAnswer {
        FinalAnswer {
            label: l.into(),
            value: v.into(),
        }
    }

    #[test]
    fn true_checks_cover_answers() {
        let r = evaluate_checks(
            &[
                chk("\\sqrt{50^2 - 14^2} = 48", "a"),
                chk("\\frac{11 \\cdot 8}{2} = 44", "b"),
                chk("\\sqrt{75} \\approx 8{,}66", "c"),
                chk(
                    "\\binom{8}{3} = \\frac{8 \\cdot 7 \\cdot 6}{3 \\cdot 2 \\cdot 1} = 56",
                    "d",
                ),
                chk("24\\,000 \\cdot 0{,}85 = 20\\,400", "e"),
                chk("\\sin 30^\\circ \\cdot 10 = 5", "f"),
                chk("\\operatorname{tg} 30^\\circ = \\frac{\\sqrt{3}}{3}", "g"),
            ],
            &[
                ans("a)", "48"),
                ans("b", "44\\text{ cm}^2"),
                ans("c", "8{,}66"),
                ans("d", "56"),
                ans("e", "20\\,400"),
                ans("f", "a = 5"),
                ans("g", "\\frac{\\sqrt{3}}{3}"),
            ],
        );
        assert!(r.hard.is_empty(), "{:?}", r.hard);
        assert!(r.coverage.is_empty(), "{:?}", r.coverage);
        assert_eq!(r.passed, 7);
    }

    #[test]
    fn false_checks_are_reported_with_recomputed_values() {
        let r = evaluate_checks(&[chk("\\sqrt{50^2 - 14^2} = 47", "a")], &[ans("a", "47")]);
        assert_eq!(r.hard.len(), 1);
        assert_eq!(r.hard[0].code, "check_false");
        assert!(r.hard[0].detail_en.contains("48"), "{}", r.hard[0].detail_en);
        assert!(!r.hard[0].detail_hu.contains('\\'));
        // The only check is false → the answer is uncovered too.
        assert_eq!(r.coverage[0].code, "answer_unchecked");
    }

    #[test]
    fn substitution_checks_and_non_numeric_answers() {
        let r = evaluate_checks(
            &[
                chk("3^2 - 7 \\cdot 3 + 12 = 0", "x_1"),
                chk("4^2 - 7 \\cdot 4 + 12 = 0", "x_2"),
                chk("(-4)^2 - 4 \\cdot 1 \\cdot 5 < 0", "c"),
            ],
            &[ans("x_1", "3"), ans("x_2", "x = 4"), ans("c", "")],
        );
        assert!(r.hard.is_empty() && r.coverage.is_empty(), "{r:?}");
    }

    #[test]
    fn unknowns_trivial_checks_and_missing_relations_are_rejected() {
        let r = evaluate_checks(
            &[chk("2x + 3 = 7", "x"), chk("48 = 48", "a"), chk("12 + 5", "")],
            &[ans("a", "48")],
        );
        let codes: Vec<&str> = r.hard.iter().map(|x| x.code.as_str()).collect();
        assert_eq!(codes, ["check_unreadable", "check_unreadable"]);
        assert!(r.hard[0].detail_en.contains("unknown"));
        // `48 = 48` is true but no link is a computation → not covered.
        assert_eq!(r.coverage[0].code, "answer_unchecked");
        assert_eq!(evaluate_checks(&[], &[]).coverage[0].code, "no_final_answers");
    }

    #[test]
    fn family_recomputed_values_cover_answers_and_spaced_thousands_merge() {
        let r = evaluate_checks_with(&[], &[ans("medián", "14")], &[Value::int(14)]);
        assert!(r.coverage.is_empty(), "{r:?}");
        let r = evaluate_checks(
            &[chk("24 000 \\cdot 0{,}85 = 20 400", "e")],
            &[ans("e", "20 400")],
        );
        assert!(r.hard.is_empty() && r.coverage.is_empty(), "{r:?}");
    }

    #[test]
    fn packed_relations_and_values_are_split_but_points_stay_whole() {
        // Recorded from deepseek-v4-pro (2026-11-30).
        let r = evaluate_checks(
            &[chk(
                "(-2) \\cdot (-1) + 5 = 7; (-2) \\cdot 0 + 5 = 5; (-2) \\cdot 3 + 5 = -1",
                "a",
            )],
            &[ans("a", "f(-1) = 7; f(0) = 5; f(3) = -1"), ans("b", "(2{,}5; 0)")],
        );
        assert!(r.hard.is_empty(), "{r:?}");
        // `b` is a point (not a number) without a tagged check → uncovered, but not split into pieces.
        assert_eq!(r.coverage.len(), 1);
        assert!(
            r.coverage[0].detail_en.contains("`b` = (2{,}5; 0)"),
            "{}",
            r.coverage[0].detail_en
        );
    }

    #[test]
    fn approx_uses_the_rounding_of_the_literal() {
        assert!(
            evaluate_checks(&[chk("\\sqrt{2} \\approx 1{,}41", "")], &[ans("x", "")])
                .hard
                .is_empty()
        );
        assert_eq!(
            evaluate_checks(&[chk("\\sqrt{2} \\approx 1{,}42", "")], &[]).hard[0].code,
            "check_false"
        );
        // `=` with an irrational side needs `\approx`.
        assert_eq!(
            evaluate_checks(&[chk("\\sqrt{2} = 1{,}41", "")], &[]).hard[0].code,
            "check_false"
        );
        assert!(
            evaluate_checks(&[chk("\\frac{5}{36} \\approx 0{,}139 < 1", "")], &[])
                .hard
                .is_empty()
        );
    }
}
