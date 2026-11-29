//! SPEC §10.1 gate 3 — B-Csoport Mathematical Sanity Suite (ADR-007).
//! Must reject: triangle a=2,b=3,c=9; x=2 in 1/(x-2); non-integer root under the integer-root invariant;
//! negative person count. Must accept valid parallel variants of every family.
#![allow(clippy::unwrap_used)]

use hm_math_core::verify::{
    Invariants, MutationCandidate, Verdict, derive_invariants, difficulty_profile, families, verify,
};
use serde_json::{Value, json};

fn cand(family: &str, params: Value, solution: Value, statement: &[&str]) -> MutationCandidate {
    MutationCandidate {
        family: family.into(),
        params,
        claimed_solution: solution,
        statement_latex: statement.iter().map(|s| s.to_string()).collect(),
    }
}

fn run(family: &str, a_params: Value, b_params: Value, solution: Value, statement: &[&str]) -> Verdict {
    let inv = derive_invariants(family, &a_params);
    verify(&cand(family, b_params, solution, statement), &inv)
}

fn assert_pass(v: &Verdict) {
    assert!(v.is_pass(), "expected pass, got {v:#?}");
}

fn assert_fails_with(v: &Verdict, code: &str) {
    assert!(
        matches!(v, Verdict::Fail { .. }),
        "expected fail with {code}, got {v:#?}"
    );
    assert!(
        v.reasons().iter().any(|r| r.code == code),
        "expected reason {code}, got {v:#?}"
    );
    for r in v.reasons() {
        assert!(!r.detail_en.is_empty() && !r.detail_hu.is_empty());
        for jargon in ["LaTeX", "JSON", "OMML", "params"] {
            assert!(
                !r.detail_hu.contains(jargon),
                "jargon in detail_hu: {}",
                r.detail_hu
            );
        }
        // "null" as a whole word is jargon; the Hungarian "nulla" ("zero") is fine.
        assert!(
            !r.detail_hu
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w == "null"),
            "jargon in detail_hu: {}",
            r.detail_hu
        );
    }
}

// ------------------------------------------------------------------------------------------------ required rejects

#[test]
fn gate3_rejects_triangle_inequality_violation() {
    let p = json!({"a": "2", "b": "3", "c": "9", "alpha": null, "beta": null, "gamma": null});
    let s = json!({"a": "2", "b": "3", "c": "9", "alpha": "0", "beta": "0", "gamma": "180", "area": "0"});
    let v = verify(
        &cand("triangle", p, s, &["a = 2", "b = 3", "c = 9"]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "triangle_inequality");
}

#[test]
fn gate3_rejects_zero_denominator_solution() {
    let a = json!({"equation": "\\frac{1}{x-3} = \\frac{2}{x}", "variable": "x"});
    let b = json!({"equation": "\\frac{x}{x-2} = \\frac{2}{x-2}", "variable": "x"});
    let v = run(
        "rational_eq",
        a,
        b,
        json!({"solutions": ["2"]}),
        &["\\frac{x}{x - 2} = \\frac{2}{x - 2}"],
    );
    assert_fails_with(&v, "zero_denominator");
    // x = 2 claimed directly for an equation containing 1/(x-2)
    let b = json!({"equation": "\\frac{1}{x-2} = 3", "variable": "x"});
    let v = verify(
        &cand("rational_eq", b, json!({"solutions": ["2"]}), &[]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "zero_denominator");
    let b = json!({"equation": "\\frac{1}{x-2} + 1 = \\frac{x-1}{x-2}", "variable": "x"});
    let v = verify(
        &cand("rational_eq", b, json!({"solutions": ["2"]}), &[]),
        &Invariants::default(),
    );
    assert!(
        v.reasons()
            .iter()
            .any(|r| r.code == "zero_denominator" || r.code == "infinite_solutions"),
        "{v:#?}"
    );
}

#[test]
fn gate3_rejects_non_integer_root_under_invariant() {
    let a = json!({"a": "1", "b": "-5", "c": "6"});
    let inv = derive_invariants("quadratic_eq", &a);
    assert!(inv.integer_roots && inv.rational_roots);
    assert_eq!(inv.real_solution_count, Some(2));
    // 2x^2 - x - 1 = 0 → roots -1/2 and 1 (correctly claimed, but not integer)
    let b = json!({"a": "2", "b": "-1", "c": "-1"});
    let v = verify(
        &cand(
            "quadratic_eq",
            b,
            json!({"roots": ["-1/2", "1"]}),
            &["2x^2 - x - 1 = 0"],
        ),
        &inv,
    );
    assert_fails_with(&v, "non_integer_root");
    // irrational roots
    let b = json!({"a": "1", "b": "-4", "c": "1"});
    let v = verify(
        &cand(
            "quadratic_eq",
            b,
            json!({"roots": ["2-\\sqrt{3}", "2+\\sqrt{3}"]}),
            &[],
        ),
        &inv,
    );
    assert_fails_with(&v, "non_integer_root");
}

#[test]
fn gate3_rejects_negative_person_count() {
    let a = json!({"equation": "x + (x + 5) = 45", "variable": "x", "quantities": [
        {"label": "fiúk száma", "expression": "x", "discrete": true},
        {"label": "lányok száma", "expression": "x + 5", "discrete": true}]});
    let inv = derive_invariants("word_integer", &a);
    assert!(inv.positive_integer_quantities);
    let b = json!({"equation": "x + (x + 12) = 4", "variable": "x", "quantities": [
        {"label": "fiúk száma", "expression": "x", "discrete": true},
        {"label": "lányok száma", "expression": "x + 12", "discrete": true}]});
    let v = verify(
        &cand(
            "word_integer",
            b,
            json!({"variable_value": "-4", "quantities": ["-4", "8"]}),
            &[],
        ),
        &inv,
    );
    assert_fails_with(&v, "non_positive_quantity");
    // non-integer people
    let b = json!({"equation": "2x + 3 = 10", "variable": "x", "quantities": [
        {"label": "tanulók száma", "expression": "x", "discrete": true}]});
    let v = verify(
        &cand(
            "word_integer",
            b,
            json!({"variable_value": "3.5", "quantities": ["3.5"]}),
            &[],
        ),
        &inv,
    );
    assert_fails_with(&v, "non_integer_quantity");
}

// ------------------------------------------------------------------------------------------------ other rejects

#[test]
fn rejects_wrong_claims_and_notation() {
    // wrong claimed root
    let p = json!({"a": "1", "b": "-7", "c": "12"});
    let v = verify(
        &cand("quadratic_eq", p.clone(), json!({"roots": ["3", "5"]}), &[]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "wrong_solution");
    assert_fails_with(&v, "missing_solution");
    // un-normalized Hungarian notation in the statement
    let v = verify(
        &cand(
            "quadratic_eq",
            p,
            json!({"roots": ["3", "4"]}),
            &["x^2 - 7x + 12 = 0", "x = 3.5", "\\tan x"],
        ),
        &Invariants::default(),
    );
    assert_fails_with(&v, "notation");
    // extraneous root of a square-root equation
    let p = json!({"equation": "\\sqrt{x+3} = x - 3", "variable": "x"});
    let v = verify(
        &cand("sqrt_eq", p, json!({"solutions": ["1", "6"]}), &[]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "extraneous_root");
    // log domain
    let p = json!({"equation": "\\lg x + \\lg(x - 3) = 1", "variable": "x"});
    let v = verify(
        &cand("log_eq", p, json!({"solutions": ["-2", "5"]}), &[]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "log_domain");
    // SSA with |sin| > 1
    let p = json!({"a": "2", "b": "5", "c": null, "alpha": "60", "beta": null, "gamma": null});
    let s = json!({"a": "2", "b": "5", "c": "1", "alpha": "60", "beta": "90", "gamma": "30", "area": null});
    let v = verify(&cand("triangle", p, s, &[]), &Invariants::default());
    assert_fails_with(&v, "trig_domain");
    // angle sum
    let p = json!({"a": "5", "b": null, "c": null, "alpha": "100", "beta": "90", "gamma": null});
    let s = json!({"a": "5", "b": "1", "c": "1", "alpha": "100", "beta": "90", "gamma": "-10", "area": null});
    assert_fails_with(
        &verify(&cand("triangle", p, s, &[]), &Invariants::default()),
        "angle_sum",
    );
    // probability > 1
    let v = verify(
        &cand(
            "probability_classic",
            json!({"favorable": "7", "total": "5"}),
            json!({"probability": "7/5"}),
            &[],
        ),
        &Invariants::default(),
    );
    assert_fails_with(&v, "favorable_exceeds_total");
    // degenerate solid
    let p = json!({"shape": "cylinder", "a": null, "b": null, "c": null, "r": "-2", "h": "5"});
    let v = verify(
        &cand("solid", p, json!({"volume": "20\\pi", "surface": "1"}), &[]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "non_positive_dimension");
    // special angle invariant
    let a = json!({"a": "10", "b": null, "c": null, "alpha": "30", "beta": "45", "gamma": null});
    let inv = derive_invariants("triangle", &a);
    assert!(inv.special_angles);
    let b = json!({"a": "10", "b": null, "c": null, "alpha": "32", "beta": "45", "gamma": null});
    let s = json!({"a": "10", "b": "13.34", "c": "17.83", "alpha": "32", "beta": "45", "gamma": "103", "area": null});
    assert_fails_with(&verify(&cand("triangle", b, s, &[]), &inv), "special_angle");
    // missing solution of a quadratic inequality
    let p = json!({"a": "1", "b": "-5", "c": "6", "relation": "<"});
    let s = json!({"intervals": [{"lower": "2", "lower_inclusive": true, "upper": "3", "upper_inclusive": true}]});
    assert_fails_with(
        &verify(&cand("inequality_quadratic", p, s, &[]), &Invariants::default()),
        "interval_mismatch",
    );
}

#[test]
fn generic_is_never_silently_green() {
    let v = verify(
        &cand("generic", json!({}), json!({}), &[]),
        &Invariants::default(),
    );
    assert!(matches!(v, Verdict::Unverifiable { .. }), "{v:#?}");
    let v = verify(
        &cand("bizarre_family", json!({}), json!({}), &[]),
        &Invariants::default(),
    );
    assert!(matches!(&v, Verdict::Unverifiable { reasons } if reasons[0].code == "unknown_family"));
    // substitution check still catches a wrong answer
    let p = json!({"equation": "x^3 = 8", "variable": "x"});
    let v = verify(
        &cand("generic", p.clone(), json!({"solutions": ["3"]}), &[]),
        &Invariants::default(),
    );
    assert_fails_with(&v, "wrong_solution");
    let v = verify(
        &cand("generic", p, json!({"solutions": ["2"]}), &[]),
        &Invariants::default(),
    );
    assert!(matches!(v, Verdict::Unverifiable { .. }));
}

// ------------------------------------------------------------------------------------------------ accepts

#[test]
fn gate3_accepts_valid_parallel_variants() {
    let cases: Vec<(&str, Value, Value, Value, Vec<&str>)> = vec![
        (
            "linear_eq",
            json!({"a": "3", "b": "-2", "c": "1", "d": "8"}),
            json!({"a": "4", "b": "1", "c": "2", "d": "11"}),
            json!({"x": "5"}),
            vec!["4x + 1 = 2x + 11"],
        ),
        (
            "quadratic_eq",
            json!({"a": "1", "b": "-5", "c": "6"}),
            json!({"a": "1", "b": "-7", "c": "12"}),
            json!({"roots": ["3", "4"]}),
            vec!["x^2 - 7x + 12 = 0"],
        ),
        (
            "quadratic_eq",
            json!({"a": "1", "b": "-2", "c": "-1"}),
            json!({"a": "1", "b": "-4", "c": "1"}),
            json!({"roots": ["2-\\sqrt{3}", "3.73"]}),
            vec![],
        ),
        (
            "rational_eq",
            json!({"equation": "\\frac{3}{x-1} = 1", "variable": "x"}),
            json!({"equation": "\\frac{5}{x-2} = 1", "variable": "x"}),
            json!({"solutions": ["7"]}),
            vec!["\\frac{5}{x - 2} = 1"],
        ),
        (
            "sqrt_eq",
            json!({"equation": "\\sqrt{x+3} = x - 3", "variable": "x"}),
            json!({"equation": "\\sqrt{x+6} = x", "variable": "x"}),
            json!({"solutions": ["3"]}),
            vec!["\\sqrt{x + 6} = x"],
        ),
        (
            "abs_eq",
            json!({"equation": "|2x - 1| = 5", "variable": "x"}),
            json!({"equation": "|2x + 3| = 7", "variable": "x"}),
            json!({"solutions": ["-5", "2"]}),
            vec!["|2x + 3| = 7"],
        ),
        (
            "exp_eq",
            json!({"equation": "2^{x+1} = 16", "variable": "x"}),
            json!({"equation": "3^{x-1} = 27", "variable": "x"}),
            json!({"solutions": ["4"]}),
            vec!["3^{x - 1} = 27"],
        ),
        (
            "exp_eq",
            json!({"equation": "4^x - 3 \\cdot 2^x + 2 = 0", "variable": "x"}),
            json!({"equation": "9^x - 4 \\cdot 3^x + 3 = 0", "variable": "x"}),
            json!({"solutions": ["0", "1"]}),
            vec![],
        ),
        (
            "log_eq",
            json!({"equation": "\\log_2(x+1) = 3", "variable": "x"}),
            json!({"equation": "\\log_3(x-2) = 2", "variable": "x"}),
            json!({"solutions": ["11"]}),
            vec!["\\log_3(x - 2) = 2"],
        ),
        (
            "log_eq",
            json!({"equation": "\\lg x + \\lg(x - 3) = 1", "variable": "x"}),
            json!({"equation": "\\log_2 x + \\log_2(x - 2) = 3", "variable": "x"}),
            json!({"solutions": ["4"]}),
            vec![],
        ),
        (
            "linear_system_2x2",
            json!({"a1": "1", "b1": "1", "c1": "5", "a2": "1", "b2": "-1", "c2": "1"}),
            json!({"a1": "2", "b1": "1", "c1": "7", "a2": "1", "b2": "-1", "c2": "-1"}),
            json!({"x": "2", "y": "3"}),
            vec!["\\begin{cases} 2x + y = 7 \\\\ x - y = -1 \\end{cases}"],
        ),
        (
            "inequality_linear",
            json!({"a": "2", "b": "-3", "c": "0", "d": "5", "relation": "<"}),
            json!({"a": "-3", "b": "1", "c": "0", "d": "10", "relation": "<="}),
            json!({"intervals": [{"lower": "-3", "lower_inclusive": true, "upper": null, "upper_inclusive": false}]}),
            vec!["-3x + 1 \\le 10"],
        ),
        (
            "inequality_quadratic",
            json!({"a": "1", "b": "-5", "c": "6", "relation": ">"}),
            json!({"a": "1", "b": "-7", "c": "12", "relation": ">="}),
            json!({"intervals": [
                {"lower": "4", "lower_inclusive": true, "upper": null, "upper_inclusive": false},
                {"lower": null, "lower_inclusive": false, "upper": "3", "upper_inclusive": true}]}),
            vec![],
        ),
        (
            "arithmetic_seq",
            json!({"a1": "2", "d": "3", "n": 10, "known_terms": []}),
            json!({"a1": "5", "d": "4", "n": 10, "known_terms": [{"index": 3, "value": "13"}]}),
            json!({"an": "41", "sn": "230"}),
            vec!["a_3 = 13"],
        ),
        (
            "geometric_seq",
            json!({"a1": "3", "q": "2", "n": 5, "known_terms": []}),
            json!({"a1": "2", "q": "3", "n": 5, "known_terms": []}),
            json!({"an": "162", "sn": "242"}),
            vec![],
        ),
        (
            "compound_interest",
            json!({"principal": "100000", "rate_percent": "5", "years": 3, "compounds_per_year": 1}),
            json!({"principal": "200000", "rate_percent": "4", "years": 3, "compounds_per_year": 1}),
            json!({"final_amount": "224973"}),
            vec!["200\\,000\\text{ Ft}"],
        ),
        (
            "triangle",
            json!({"a": "5", "b": "7", "c": "8", "alpha": null, "beta": null, "gamma": null}),
            json!({"a": "3", "b": "5", "c": "7", "alpha": null, "beta": null, "gamma": null}),
            json!({"a": "3", "b": "5", "c": "7", "alpha": "21.79", "beta": "38.21", "gamma": "120", "area": "6.50"}),
            vec!["a = 3\\text{ cm}", "\\gamma = 120^\\circ"],
        ),
        (
            "triangle",
            json!({"a": "10", "b": null, "c": null, "alpha": "30", "beta": "45", "gamma": null}),
            json!({"a": "8", "b": null, "c": null, "alpha": "30", "beta": "60", "gamma": null}),
            json!({"a": "8", "b": "8\\sqrt{3}", "c": "16", "alpha": "30", "beta": "60", "gamma": "90", "area": "32\\sqrt{3}"}),
            vec![],
        ),
        (
            "right_triangle",
            json!({"leg_a": "3", "leg_b": "4", "hypotenuse": null}),
            json!({"leg_a": "5", "leg_b": null, "hypotenuse": "13"}),
            json!({"leg_a": "5", "leg_b": "12", "hypotenuse": "13", "area": "30"}),
            vec![],
        ),
        (
            "right_triangle",
            json!({"leg_a": "2", "leg_b": "3", "hypotenuse": null}),
            json!({"leg_a": "2", "leg_b": "5", "hypotenuse": null}),
            json!({"leg_a": "2", "leg_b": "5", "hypotenuse": "\\sqrt{29}", "area": "5"}),
            vec![],
        ),
        (
            "solid",
            json!({"shape": "cylinder", "a": null, "b": null, "c": null, "r": "2", "h": "5"}),
            json!({"shape": "cylinder", "a": null, "b": null, "c": null, "r": "3", "h": "4"}),
            json!({"volume": "36\\pi", "surface": "131.95"}),
            vec!["r = 3\\text{ cm}"],
        ),
        (
            "solid",
            json!({"shape": "cuboid", "a": "2", "b": "3", "c": "4", "r": null, "h": null}),
            json!({"shape": "cuboid", "a": "3", "b": "4", "c": "5", "r": null, "h": null}),
            json!({"volume": "60", "surface": "94"}),
            vec![],
        ),
        (
            "word_integer",
            json!({"equation": "x + (x + 5) = 45", "variable": "x", "quantities": [
                {"label": "fiúk", "expression": "x", "discrete": true}, {"label": "lányok", "expression": "x + 5", "discrete": true}]}),
            json!({"equation": "x + (x + 4) = 30", "variable": "x", "quantities": [
                {"label": "fiúk", "expression": "x", "discrete": true}, {"label": "lányok", "expression": "x + 4", "discrete": true}]}),
            json!({"variable_value": "13", "quantities": ["13", "17"]}),
            vec![],
        ),
        (
            "probability_classic",
            json!({"favorable": "3", "total": "8"}),
            json!({"favorable": "\\binom{3}{2}", "total": "\\binom{6}{2}"}),
            json!({"probability": "0.2"}),
            vec![],
        ),
        (
            "probability_classic",
            json!({"favorable": "1", "total": "6"}),
            json!({"favorable": "5", "total": "36"}),
            json!({"probability": "13.89%"}),
            vec![],
        ),
        (
            "statistics_dataset",
            json!({"data": ["2", "4", "4", "6"]}),
            json!({"data": ["1", "3", "3", "5", "8"]}),
            json!({"mean": "4", "median": "3", "modes": ["3"], "std_dev": "2.37"}),
            vec![],
        ),
    ];
    let mut covered = std::collections::BTreeSet::new();
    for (family, a, b, s, st) in cases {
        let v = run(family, a, b.clone(), s.clone(), &st);
        assert_pass(&v);
        covered.insert(family);
    }
    // every family except the deliberately never-green `generic` has an accepted variant
    for f in families() {
        assert!(
            f.code == "generic" || covered.contains(f.code),
            "no accept case for family {}",
            f.code
        );
    }
}

#[test]
fn families_are_documented() {
    let fams = families();
    assert_eq!(fams.len(), 20);
    for f in &fams {
        assert!(!f.description_en.is_empty());
        assert_eq!(f.params_schema["type"], "object", "{}", f.code);
        assert_eq!(f.solution_schema["type"], "object", "{}", f.code);
    }
    let codes: Vec<&str> = fams.iter().map(|f| f.code).collect();
    for c in [
        "linear_eq",
        "quadratic_eq",
        "triangle",
        "word_integer",
        "generic",
        "statistics_dataset",
    ] {
        assert!(codes.contains(&c));
    }
}

#[test]
fn difficulty_profiles_are_comparable() {
    let a = difficulty_profile("quadratic_eq", &json!({"a": "1", "b": "-5", "c": "6"}), 2);
    let b = difficulty_profile("quadratic_eq", &json!({"a": "1", "b": "-7", "c": "12"}), 2);
    let hard = difficulty_profile("quadratic_eq", &json!({"a": "3", "b": "-1.5", "c": "-170"}), 2);
    assert_eq!(a.steps, b.steps);
    assert!((a.score - b.score).abs() < 0.2, "{a:?} {b:?}");
    assert!(hard.score > b.score);
    assert_eq!(b.magnitude, 12.0);
    let r = difficulty_profile(
        "sqrt_eq",
        &json!({"equation": "\\sqrt{x+3} = x - 3", "variable": "x"}),
        3,
    );
    assert!(r.steps >= 5, "{r:?}");
}

#[test]
fn verdict_reasons_are_precise() {
    let p = json!({"a": "2", "b": "3", "c": "9", "alpha": null, "beta": null, "gamma": null});
    let s = json!({"a": "2", "b": "3", "c": "9", "alpha": "1", "beta": "1", "gamma": "178", "area": null});
    let v = verify(&cand("triangle", p, s, &[]), &Invariants::default());
    let r = &v.reasons()[0];
    assert!(r.detail_en.contains("2 + 3 <= 9"), "{}", r.detail_en);
    assert!(r.detail_hu.contains("2 + 3 ≤ 9"), "{}", r.detail_hu);
}
