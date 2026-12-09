//! Deterministic Group B sanity verifier (ADR-007). Public contract used by `hm-ai`'s mutation pipeline.
//!
//! Flow: stage 1 (Tier 2) classifies the Group A problem into a *family* with family-specific `params`;
//! [`derive_invariants`] recomputes the invariants of A locally (never trusting the model); stage 2 returns a
//! [`MutationCandidate`] for B; [`verify`] recomputes everything with exact arithmetic and returns a [`Verdict`].

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Outcome of verifying one mutated problem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    /// Every deterministic check passed.
    Pass,
    /// At least one check failed — retry with `reasons` fed back to the model (max 3 attempts).
    Fail { reasons: Vec<FailReason> },
    /// The family cannot be verified deterministically (`generic`): never silently green — the UI shows the amber
    /// "Kézi ellenőrzés javasolt" badge. Retrying does not help.
    Unverifiable { reasons: Vec<FailReason> },
}

impl Verdict {
    pub fn is_pass(&self) -> bool {
        matches!(self, Verdict::Pass)
    }

    pub fn reasons(&self) -> &[FailReason] {
        match self {
            Verdict::Pass => &[],
            Verdict::Fail { reasons } | Verdict::Unverifiable { reasons } => reasons,
        }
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

/// Invariants of the Group A problem that Group B must preserve. Computed locally by [`derive_invariants`];
/// unknown/irrelevant flags stay `false`/`None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invariants {
    /// All real roots/solutions are integers.
    pub integer_roots: bool,
    /// All real roots/solutions are rational.
    pub rational_roots: bool,
    /// Number of distinct real solutions (e.g. quadratic with D > 0 → 2).
    pub real_solution_count: Option<u8>,
    /// Discrete quantities (people, coins, ages …) must be positive integers.
    pub positive_integer_quantities: bool,
    /// Angles are "special" (multiples of 30° or 45°) so exact trig values exist.
    pub special_angles: bool,
}

/// A Group B draft as returned by the Tier 2 model (structured output).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MutationCandidate {
    /// Family code from [`families`], e.g. `quadratic_eq`.
    pub family: String,
    /// Family-specific parameters (shape: `FamilyInfo::params_schema`).
    pub params: Value,
    /// The model's claimed solution (shape: `FamilyInfo::solution_schema`). Recomputed, never trusted.
    pub claimed_solution: Value,
    /// Every math segment of the B statement (canonical LaTeX) — notation-linted.
    pub statement_latex: Vec<String>,
}

/// A verifiable problem family (ADR-007 §2).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FamilyInfo {
    pub code: &'static str,
    /// What the family covers and how `params` / `claimed_solution` are shaped (English, goes into prompts).
    pub description_en: &'static str,
    /// JSON Schema for `params` (used for provider structured output + local validation).
    pub params_schema: Value,
    /// JSON Schema for `claimed_solution`.
    pub solution_schema: Value,
}

/// Structural difficulty metrics used for the A/B parity badge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DifficultyProfile {
    /// Comparable scalar (higher = harder). Same family + same structure ⇒ comparable values.
    pub score: f64,
    /// Estimated solution steps.
    pub steps: u8,
    /// Largest absolute number appearing in params/solution (magnitude effect on difficulty).
    pub magnitude: f64,
}

pub mod checks;
mod families;
pub mod figures;
mod util;

pub use checks::{
    COVERAGE_CODES, CheckReport, FinalAnswer, NumericCheck, evaluate_checks, evaluate_checks_with,
};

use families::EqKind;
use util::{nullable_num_schema, num_schema, obj_schema, reason};

const NUM: &str =
    "exact number as a string: integer (\"-3\"), decimal with a period (\"2.5\") or fraction (\"7/2\")";
const NUM_OR_FORMULA: &str = "number as a string: integer, decimal with a period (\"2.5\"), fraction (\"7/2\"), or a LaTeX \
formula for irrational values (\"1+\\\\sqrt{2}\", \"36\\\\pi\"); rounded decimals are compared within their last digit";

fn eq_schema() -> Value {
    obj_schema(
        serde_json::json!({
            "equation": {"type": "string", "description": "the equation in canonical LaTeX with exactly one `=`, e.g. \\frac{3}{x-2} = 1"},
            "variable": {"type": "string", "description": "the unknown, a single letter, usually \"x\""}
        }),
        &["equation", "variable"],
    )
}

fn solutions_schema() -> Value {
    obj_schema(
        serde_json::json!({"solutions": {"type": "array", "items": num_schema(NUM_OR_FORMULA),
            "description": "ALL distinct real solutions in ascending order (empty list if there is none); extraneous roots must be left out"}}),
        &["solutions"],
    )
}

fn interval_schema() -> Value {
    obj_schema(
        serde_json::json!({"intervals": {"type": "array", "description": "the solution set as disjoint intervals in ascending order; empty list = no solution; a single interval with both ends null = all real numbers; a single point p = {lower: p, lower_inclusive: true, upper: p, upper_inclusive: true}",
            "items": obj_schema(serde_json::json!({
                "lower": nullable_num_schema("left end, null for -infinity"),
                "lower_inclusive": {"type": "boolean"},
                "upper": nullable_num_schema("right end, null for +infinity"),
                "upper_inclusive": {"type": "boolean"}
            }), &["lower", "lower_inclusive", "upper", "upper_inclusive"])}}),
        &["intervals"],
    )
}

fn coeffs(names: &[&str]) -> Value {
    let props: serde_json::Map<String, Value> =
        names.iter().map(|n| (n.to_string(), num_schema(NUM))).collect();
    obj_schema(Value::Object(props), names)
}

fn seq_schema(ratio: &str) -> Value {
    obj_schema(
        serde_json::json!({
            "a1": num_schema(NUM),
            ratio: num_schema(NUM),
            "n": {"type": "integer", "description": "index of the asked term / number of terms summed (positive)"},
            "known_terms": {"type": "array", "description": "every term value stated in the problem text (may be empty)",
                "items": obj_schema(serde_json::json!({"index": {"type": "integer"}, "value": num_schema(NUM)}), &["index", "value"])}
        }),
        &["a1", ratio, "n", "known_terms"],
    )
}

/// All supported families (the router lists these codes in the stage-1 prompt).
pub fn families() -> Vec<FamilyInfo> {
    let json = |v: Value| v;
    vec![
        FamilyInfo {
            code: "linear_eq",
            description_en: "Linear equation in one unknown, normalized to a*x + b = c*x + d with a != c. params {a,b,c,d} are exact numbers (strings). claimed_solution {x}: the unique solution.",
            params_schema: coeffs(&["a", "b", "c", "d"]),
            solution_schema: obj_schema(serde_json::json!({"x": num_schema(NUM)}), &["x"]),
        },
        FamilyInfo {
            code: "quadratic_eq",
            description_en: "Quadratic equation a*x^2 + b*x + c = 0 with a != 0. params {a,b,c} are exact numbers (strings). claimed_solution {roots}: all distinct real roots in ascending order (a double root once, empty list if the discriminant is negative). Irrational roots may be given as LaTeX formulas such as \"2-\\sqrt{3}\".",
            params_schema: coeffs(&["a", "b", "c"]),
            solution_schema: obj_schema(
                serde_json::json!({"roots": {"type": "array", "items": num_schema(NUM_OR_FORMULA)}}),
                &["roots"],
            ),
        },
        FamilyInfo {
            code: "rational_eq",
            description_en: "Equation with the unknown in a denominator (\"törtes egyenlet\"). params {equation, variable}: the whole equation in canonical LaTeX (\\frac{..}{..}, \\cdot) with exactly one `=`. claimed_solution {solutions}: all real solutions; values that make any denominator zero are NOT solutions.",
            params_schema: eq_schema(),
            solution_schema: solutions_schema(),
        },
        FamilyInfo {
            code: "sqrt_eq",
            description_en: "Equation with the unknown under a square root (\"négyzetgyökös egyenlet\"). params {equation, variable} in canonical LaTeX (\\sqrt{..}). claimed_solution {solutions}: all real solutions after checking; extraneous roots introduced by squaring must be excluded.",
            params_schema: eq_schema(),
            solution_schema: solutions_schema(),
        },
        FamilyInfo {
            code: "abs_eq",
            description_en: "Equation with absolute values of expressions in the unknown (written |..|). params {equation, variable} in canonical LaTeX. claimed_solution {solutions}: all real solutions.",
            params_schema: eq_schema(),
            solution_schema: solutions_schema(),
        },
        FamilyInfo {
            code: "exp_eq",
            description_en: "Exponential equation, the unknown appears in an exponent (e.g. 2^{x+1} = 16, 3^{2x} - 4 \\cdot 3^x + 3 = 0). params {equation, variable} in canonical LaTeX. claimed_solution {solutions}: all real solutions (exact values or LaTeX formulas such as \\log_2 5).",
            params_schema: eq_schema(),
            solution_schema: solutions_schema(),
        },
        FamilyInfo {
            code: "log_eq",
            description_en: "Logarithmic equation (\\log_a, \\lg = base 10, \\ln). params {equation, variable} in canonical LaTeX. claimed_solution {solutions}: all real solutions; every logarithm argument must be positive and every base positive and != 1 at a solution.",
            params_schema: eq_schema(),
            solution_schema: solutions_schema(),
        },
        FamilyInfo {
            code: "linear_system_2x2",
            description_en: "System of two linear equations a1*x + b1*y = c1, a2*x + b2*y = c2 with a unique solution (a1*b2 - a2*b1 != 0). params {a1,b1,c1,a2,b2,c2} exact numbers. claimed_solution {x, y}.",
            params_schema: coeffs(&["a1", "b1", "c1", "a2", "b2", "c2"]),
            solution_schema: obj_schema(
                serde_json::json!({"x": num_schema(NUM), "y": num_schema(NUM)}),
                &["x", "y"],
            ),
        },
        FamilyInfo {
            code: "inequality_linear",
            description_en: "Linear inequality a*x + b REL c*x + d. params {a,b,c,d} exact numbers and relation, one of \"<\", \"<=\", \">\", \">=\". claimed_solution {intervals}: the solution set as intervals (null ends = infinity).",
            params_schema: obj_schema(
                serde_json::json!({"a": num_schema(NUM), "b": num_schema(NUM), "c": num_schema(NUM), "d": num_schema(NUM),
                "relation": {"type": "string", "enum": ["<", "<=", ">", ">="]}}),
                &["a", "b", "c", "d", "relation"],
            ),
            solution_schema: interval_schema(),
        },
        FamilyInfo {
            code: "inequality_quadratic",
            description_en: "Quadratic inequality a*x^2 + b*x + c REL 0 with a != 0. params {a,b,c} exact numbers and relation, one of \"<\", \"<=\", \">\", \">=\". claimed_solution {intervals}: the solution set as intervals (null ends = infinity; irrational ends as LaTeX formulas).",
            params_schema: obj_schema(
                serde_json::json!({"a": num_schema(NUM), "b": num_schema(NUM), "c": num_schema(NUM),
                "relation": {"type": "string", "enum": ["<", "<=", ">", ">="]}}),
                &["a", "b", "c", "relation"],
            ),
            solution_schema: interval_schema(),
        },
        FamilyInfo {
            code: "arithmetic_seq",
            description_en: "Arithmetic sequence with first term a1 and common difference d. params {a1, d, n, known_terms}: n is the index asked; known_terms lists every term given in the text as {index, value}. claimed_solution {an, sn}: the n-th term a_n = a1 + (n-1)d and the sum of the first n terms S_n.",
            params_schema: seq_schema("d"),
            solution_schema: obj_schema(
                serde_json::json!({"an": num_schema(NUM), "sn": num_schema(NUM)}),
                &["an", "sn"],
            ),
        },
        FamilyInfo {
            code: "geometric_seq",
            description_en: "Geometric sequence with first term a1 != 0 and common ratio q != 0. params {a1, q, n, known_terms}: n is the index asked; known_terms lists every term given in the text as {index, value}. claimed_solution {an, sn}: a_n = a1*q^(n-1) and the sum of the first n terms S_n.",
            params_schema: seq_schema("q"),
            solution_schema: obj_schema(
                serde_json::json!({"an": num_schema(NUM), "sn": num_schema(NUM)}),
                &["an", "sn"],
            ),
        },
        FamilyInfo {
            code: "compound_interest",
            description_en: "Compound interest: final = principal * (1 + rate_percent/(100*compounds_per_year))^(years*compounds_per_year). params {principal, rate_percent, years (integer), compounds_per_year (integer, 1 = yearly)}. claimed_solution {final_amount}: may be rounded (to whole units or 2 decimals); the rounding is accepted.",
            params_schema: obj_schema(
                serde_json::json!({"principal": num_schema(NUM), "rate_percent": num_schema(NUM),
                "years": {"type": "integer"}, "compounds_per_year": {"type": "integer"}}),
                &["principal", "rate_percent", "years", "compounds_per_year"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"final_amount": num_schema(NUM)}),
                &["final_amount"],
            ),
        },
        FamilyInfo {
            code: "triangle",
            description_en: "General triangle with sides a, b, c opposite to angles alpha, beta, gamma (degrees). params: exactly the parts GIVEN in the text, the others null (3 sides; 2 sides + 1 angle; or 1 side + 2 angles). claimed_solution: the complete triangle {a, b, c, alpha, beta, gamma, area} (rounded decimals accepted within their last digit; area may be null). Checked: positive sides, strict triangle inequality, angle sum 180, |sin| <= 1, law of sines/cosines.",
            params_schema: obj_schema(
                serde_json::json!({"a": nullable_num_schema(NUM), "b": nullable_num_schema(NUM), "c": nullable_num_schema(NUM),
                "alpha": nullable_num_schema(NUM), "beta": nullable_num_schema(NUM), "gamma": nullable_num_schema(NUM)}),
                &["a", "b", "c", "alpha", "beta", "gamma"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"a": num_schema(NUM_OR_FORMULA), "b": num_schema(NUM_OR_FORMULA), "c": num_schema(NUM_OR_FORMULA),
                "alpha": num_schema(NUM_OR_FORMULA), "beta": num_schema(NUM_OR_FORMULA), "gamma": num_schema(NUM_OR_FORMULA), "area": nullable_num_schema(NUM_OR_FORMULA)}),
                &["a", "b", "c", "alpha", "beta", "gamma", "area"],
            ),
        },
        FamilyInfo {
            code: "right_triangle",
            description_en: "Right triangle (Pythagoras). params {leg_a, leg_b, hypotenuse}: exactly two given, the third null. claimed_solution {leg_a, leg_b, hypotenuse, area} (irrational lengths as LaTeX formulas like \"\\sqrt{13}\" or rounded decimals; area may be null).",
            params_schema: obj_schema(
                serde_json::json!({"leg_a": nullable_num_schema(NUM), "leg_b": nullable_num_schema(NUM), "hypotenuse": nullable_num_schema(NUM)}),
                &["leg_a", "leg_b", "hypotenuse"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"leg_a": num_schema(NUM_OR_FORMULA), "leg_b": num_schema(NUM_OR_FORMULA),
                "hypotenuse": num_schema(NUM_OR_FORMULA), "area": nullable_num_schema(NUM_OR_FORMULA)}),
                &["leg_a", "leg_b", "hypotenuse", "area"],
            ),
        },
        FamilyInfo {
            code: "solid",
            description_en: "Volume and total surface area of a solid. params {shape, a, b, c, r, h}: shape is one of cube (a), cuboid (a, b, c), cylinder (r, h), cone (r, h), sphere (r), square_pyramid (base edge a, height h), triangular_prism (equilateral base edge a, height h); unused dimensions null. claimed_solution {volume, surface} (exact LaTeX such as \"36\\pi\" or rounded decimals).",
            params_schema: obj_schema(
                serde_json::json!({
                "shape": {"type": "string", "enum": ["cube", "cuboid", "cylinder", "cone", "sphere", "square_pyramid", "triangular_prism"]},
                "a": nullable_num_schema(NUM), "b": nullable_num_schema(NUM), "c": nullable_num_schema(NUM),
                "r": nullable_num_schema(NUM), "h": nullable_num_schema(NUM)}),
                &["shape", "a", "b", "c", "r", "h"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"volume": num_schema(NUM_OR_FORMULA), "surface": num_schema(NUM_OR_FORMULA)}),
                &["volume", "surface"],
            ),
        },
        FamilyInfo {
            code: "word_integer",
            description_en: "Word problem modelled by one equation in one unknown. params {equation, variable, quantities}: equation in canonical LaTeX; quantities lists every quantity asked or derived as {label, expression (LaTeX in the variable), discrete (true for people, objects, coins, ages: must be positive integers)}. claimed_solution {variable_value, quantities}: the value of the unknown and each quantity in the same order.",
            params_schema: obj_schema(
                serde_json::json!({
                    "equation": {"type": "string"}, "variable": {"type": "string"},
                    "quantities": {"type": "array", "items": obj_schema(serde_json::json!({"label": {"type": "string"}, "expression": {"type": "string"}, "discrete": {"type": "boolean"}}), &["label", "expression", "discrete"])}
                }),
                &["equation", "variable", "quantities"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"variable_value": num_schema(NUM), "quantities": {"type": "array", "items": num_schema(NUM)}}),
                &["variable_value", "quantities"],
            ),
        },
        FamilyInfo {
            code: "probability_classic",
            description_en: "Classical probability = favorable / total. params {favorable, total}: non-negative integers, or LaTeX expressions evaluating to integers (\"\\binom{5}{2}\", \"6^2\"). claimed_solution {probability}: fraction (\"3/8\"), decimal (\"0.375\") or percentage (\"37.5%\").",
            params_schema: obj_schema(
                serde_json::json!({"favorable": {"type": "string"}, "total": {"type": "string"}}),
                &["favorable", "total"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"probability": {"type": "string"}}),
                &["probability"],
            ),
        },
        FamilyInfo {
            code: "statistics_dataset",
            description_en: "Statistics of a data set. params {data}: list of exact numbers. claimed_solution {mean, median, modes, std_dev}: arithmetic mean, median, all modes (empty list allowed when every value occurs equally often), and the population standard deviation sqrt(sum (x - mean)^2 / n) (\"szórás\").",
            params_schema: obj_schema(
                serde_json::json!({"data": {"type": "array", "items": num_schema(NUM)}}),
                &["data"],
            ),
            solution_schema: obj_schema(
                serde_json::json!({"mean": num_schema(NUM_OR_FORMULA), "median": num_schema(NUM), "modes": {"type": "array", "items": num_schema(NUM)}, "std_dev": num_schema(NUM_OR_FORMULA)}),
                &["mean", "median", "modes", "std_dev"],
            ),
        },
        FamilyInfo {
            code: "generic",
            description_en: "Anything not covered by another family with ONE parameter set (multi-part problems, functions, sets, percentages, combinatorics, geometry beyond one right triangle …). No params: its correctness is established only by the numeric checks, so every final answer needs a check that recomputes it.",
            params_schema: json(serde_json::json!({"type": "object"})),
            solution_schema: json(serde_json::json!({"type": "object"})),
        },
    ]
}

fn eq_kind(family: &str) -> Option<EqKind> {
    Some(match family {
        "rational_eq" => EqKind::Rational,
        "sqrt_eq" => EqKind::Sqrt,
        "abs_eq" => EqKind::Abs,
        "exp_eq" => EqKind::Exp,
        "log_eq" => EqKind::Log,
        _ => return None,
    })
}

/// Recomputes the invariants of a Group A problem from its classified params.
pub fn derive_invariants(family: &str, params: &Value) -> Invariants {
    if let Some(kind) = eq_kind(family) {
        return families::derive_equation(kind, params);
    }
    match family {
        "linear_eq" => families::derive_linear_eq(params),
        "quadratic_eq" => families::derive_quadratic_eq(params),
        "linear_system_2x2" => families::derive_linear_system(params),
        "inequality_linear" => families::derive_inequality_linear(params),
        "inequality_quadratic" => families::derive_inequality_quadratic(params),
        "arithmetic_seq" => families::derive_sequence(false, params),
        "geometric_seq" => families::derive_sequence(true, params),
        "triangle" => families::derive_triangle(params),
        "right_triangle" => families::derive_right_triangle(params),
        "word_integer" => families::derive_word_integer(params),
        "statistics_dataset" => families::derive_statistics(params),
        _ => Invariants::default(),
    }
}

/// Hungarian notation lint of the statement's math segments: every segment must already be canonical.
pub fn lint_statement(segments: &[String]) -> Vec<FailReason> {
    let mut out = Vec::new();
    for seg in segments {
        let raw = seg
            .trim()
            .trim_start_matches("$$")
            .trim_end_matches("$$")
            .trim_matches('$');
        let n = crate::normalize(raw);
        let as_is = crate::latex::emit(&crate::parser::parse(raw).0);
        let unknown = n
            .warnings
            .iter()
            .any(|w| w.code == crate::WarningCode::UnknownCommand);
        if unknown {
            out.push(reason(
                "unknown_command",
                format!("the statement formula `{raw}` uses a command outside the supported LaTeX subset"),
                "A feladat egyik képletében ismeretlen jelölés szerepel.",
            ));
        }
        if n.latex != as_is {
            let mut codes: Vec<String> = n
                .warnings
                .iter()
                .filter(|w| w.code != crate::WarningCode::Ambiguous)
                .map(|w| {
                    serde_json::to_value(&w.code)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default()
                })
                .collect();
            codes.dedup();
            out.push(reason(
                "notation",
                format!(
                    "the statement formula `{raw}` is not in Hungarian notation ({}); write it as `{}`",
                    if codes.is_empty() { "non-canonical form".to_string() } else { codes.join(", ") },
                    n.latex
                ),
                "A feladat egyik képlete nem a magyar jelölési szabályok szerint szerepel (például tizedesvessző, tg/ctg, pontosvessző a koordinátákban).",
            ));
        }
    }
    out
}

/// ADR-017 contract: the family verifier (when the family is known) **plus** the general recomputation channel.
///
/// * any family failure, false or unreadable check → `Fail` (retryable; the English details go back to the model);
/// * every check true and every final answer covered (see [`checks`]) → `Pass` — also for `generic`, because each
///   final answer was recomputed from concrete numbers;
/// * otherwise (missing evidence only) → `Fail` with the coverage codes of [`COVERAGE_CODES`]; the pipeline retries a
///   bounded number of times and then ships the draft amber („Kézi ellenőrzés javasolt”), never green.
pub fn verify_variant(
    candidate: &MutationCandidate,
    invariants: &Invariants,
    checks: &[NumericCheck],
    answers: &[FinalAnswer],
) -> Verdict {
    combine_variant(verify(candidate, invariants), candidate, checks, answers)
}

/// The ADR-017 combination for an already computed family verdict (so test doubles can script the family part).
/// A family `Pass` also covers final answers equal to a value of the (recomputed and accepted) claimed solution;
/// `Unverifiable` (generic) contributes nothing.
pub fn combine_variant(
    family: Verdict,
    candidate: &MutationCandidate,
    checks: &[NumericCheck],
    answers: &[FinalAnswer],
) -> Verdict {
    let (mut reasons, recomputed) = match family {
        Verdict::Pass => (Vec::new(), claimed_values(&candidate.claimed_solution)),
        Verdict::Unverifiable { .. } => (Vec::new(), Vec::new()),
        Verdict::Fail { reasons } => (reasons, Vec::new()),
    };
    let report = evaluate_checks_with(checks, answers, &recomputed);
    reasons.extend(report.hard);
    reasons.extend(report.coverage);
    if reasons.is_empty() {
        Verdict::Pass
    } else {
        Verdict::Fail { reasons }
    }
}

/// Every number in a claimed solution (strings and numbers at any depth).
fn claimed_values(v: &Value) -> Vec<crate::eval::Value> {
    let mut out = Vec::new();
    fn walk(v: &Value, out: &mut Vec<crate::eval::Value>) {
        match v {
            Value::Array(a) => a.iter().for_each(|c| walk(c, out)),
            Value::Object(m) => m.values().for_each(|c| walk(c, out)),
            Value::String(_) | Value::Number(_) => {
                if let Some(n) = util::parse_num(v) {
                    out.push(n.v);
                }
            }
            _ => {}
        }
    }
    walk(v, &mut out);
    out
}

/// Verifies a Group B candidate against the A invariants (and the candidate's own internal consistency).
pub fn verify(candidate: &MutationCandidate, invariants: &Invariants) -> Verdict {
    let mut reasons = lint_statement(&candidate.statement_latex);
    let (p, s, inv) = (&candidate.params, &candidate.claimed_solution, invariants);
    let family = candidate.family.as_str();
    if let Some(kind) = eq_kind(family) {
        families::equation_family(kind, p, s, inv, &mut reasons);
    } else {
        match family {
            "linear_eq" => families::linear_eq(p, s, inv, &mut reasons),
            "quadratic_eq" => families::quadratic_eq(p, s, inv, &mut reasons),
            "linear_system_2x2" => families::linear_system_2x2(p, s, inv, &mut reasons),
            "inequality_linear" => families::inequality_linear(p, s, inv, &mut reasons),
            "inequality_quadratic" => families::inequality_quadratic(p, s, inv, &mut reasons),
            "arithmetic_seq" => families::sequence_family(false, p, s, inv, &mut reasons),
            "geometric_seq" => families::sequence_family(true, p, s, inv, &mut reasons),
            "compound_interest" => families::compound_interest(p, s, inv, &mut reasons),
            "triangle" => families::triangle(p, s, inv, &mut reasons),
            "right_triangle" => families::right_triangle(p, s, inv, &mut reasons),
            "solid" => families::solid(p, s, inv, &mut reasons),
            "word_integer" => families::word_integer(p, s, inv, &mut reasons),
            "probability_classic" => families::probability_classic(p, s, inv, &mut reasons),
            "statistics_dataset" => families::statistics_dataset(p, s, inv, &mut reasons),
            other => {
                families::generic(p, s, &mut reasons);
                if !reasons.is_empty() {
                    return Verdict::Fail { reasons };
                }
                let r = if other == "generic" {
                    reason(
                        "generic_family",
                        "this problem family has no deterministic verifier; a teacher must check it manually",
                        "Ez a feladattípus nem ellenőrizhető automatikusan, kézi ellenőrzés javasolt.",
                    )
                } else {
                    reason(
                        "unknown_family",
                        format!("unknown family `{other}`; treated as generic (manual check required)"),
                        "Ismeretlen feladattípus, kézi ellenőrzés javasolt.",
                    )
                };
                return Verdict::Unverifiable { reasons: vec![r] };
            }
        }
    }
    if reasons.is_empty() {
        Verdict::Pass
    } else {
        Verdict::Fail { reasons }
    }
}

/// Difficulty metrics for parity comparison.
///
/// `steps` = base step count of the family + structural extras (irrational roots, extraneous roots, several
/// solutions, an indirect triangle case); `magnitude` = largest absolute number in the params;
/// `score = nehezseg + 0.5·steps + 0.25·log10(1 + magnitude) + 0.5·[fractions/decimals in params]`.
pub fn difficulty_profile(family: &str, params: &Value, nehezseg: u8) -> DifficultyProfile {
    let base: u8 = match family {
        "linear_eq"
        | "inequality_linear"
        | "arithmetic_seq"
        | "geometric_seq"
        | "compound_interest"
        | "right_triangle"
        | "solid"
        | "probability_classic" => 2,
        "quadratic_eq"
        | "abs_eq"
        | "exp_eq"
        | "linear_system_2x2"
        | "inequality_quadratic"
        | "triangle"
        | "word_integer"
        | "statistics_dataset"
        | "generic" => 3,
        "rational_eq" | "sqrt_eq" | "log_eq" => 4,
        _ => 3,
    };
    let steps = base.saturating_add(families::extra_steps(family, params));
    let mut mags = Vec::new();
    families::magnitudes(params, &mut mags);
    let magnitude = mags.into_iter().filter(|m| m.is_finite()).fold(0.0, f64::max);
    let fractions = if families::has_fractions(params) { 0.5 } else { 0.0 };
    let score = f64::from(nehezseg) + 0.5 * f64::from(steps) + 0.25 * (1.0 + magnitude).log10() + fractions;
    DifficultyProfile {
        score,
        steps,
        magnitude,
    }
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
