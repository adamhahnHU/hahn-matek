//! Family verifiers (ADR-007 §2): each recomputes the answer from `params` with exact arithmetic, compares the
//! model's claim, and checks the family invariants. `derive_*` compute the invariants of a Group A problem.

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};
use serde_json::Value as Json;

use super::util::*;
use super::{FailReason, Invariants};
use crate::eval::{
    Env, Expr, Rel, Value, add_value, div_value, exact_root, mul_value, parse_relation, pow_value, rat,
    rat_to_f64, sub_value,
};
use crate::poly::{Poly, Root};
use crate::solve::{Solutions, check_root, solve};

type Out = Vec<FailReason>;

macro_rules! req {
    ($e:expr, $out:expr) => {
        match $e {
            Ok(v) => v,
            Err(r) => {
                $out.push(r);
                return;
            }
        }
    };
}

fn int_rat(n: i64) -> BigRational {
    BigRational::from_integer(BigInt::from(n))
}

fn wrong(field: &str, claimed: &Num, truth: &Value) -> FailReason {
    reason(
        "wrong_value",
        format!(
            "claimed {field} = {} but the correct value is {}",
            fmt_value(&claimed.v),
            fmt_value(truth)
        ),
        format!(
            "A megadott eredmény ({}) hibás, a helyes érték {}.",
            fmt_hu(&claimed.v),
            fmt_hu(truth)
        ),
    )
}

fn compare(field: &str, claimed: &Num, truth: &Value, out: &mut Out) {
    if !matches(claimed, truth) {
        out.push(wrong(field, claimed, truth));
    }
}

fn check_integer_answers(values: &[Value], inv: &Invariants, out: &mut Out) {
    if inv.integer_roots && values.iter().any(|v| !v.is_integer()) {
        out.push(reason(
            "non_integer_result",
            format!(
                "the original problem has integer results, but this variant gives {}; choose parameters with integer results",
                fmt_list(values)
            ),
            "Az eredeti feladat eredménye egész szám, ennél a változatnál viszont nem az.",
        ));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// shared root-set checks
// ---------------------------------------------------------------------------------------------------------------

fn root_invariants(roots: &[Root], inv: &Invariants, out: &mut Out) {
    if inv.integer_roots
        && roots
            .iter()
            .any(|r| !matches!(r, Root::Exact(q) if q.is_integer()))
    {
        let vals: Vec<Value> = roots.iter().map(root_val).collect();
        out.push(reason(
            "non_integer_root",
            format!(
                "the original problem has only integer solutions, but this variant has solutions {}",
                fmt_list(&vals)
            ),
            "Az eredeti feladat megoldásai egész számok, ennél a változatnál viszont nem.",
        ));
    } else if inv.rational_roots && roots.iter().any(|r| matches!(r, Root::Approx(_))) {
        out.push(reason(
            "irrational_roots",
            "the original problem has rational solutions, but this variant has irrational solutions",
            "Az eredeti feladat megoldásai racionálisak, ennél a változatnál viszont irracionális megoldás is van.",
        ));
    }
    if let Some(n) = inv.real_solution_count
        && roots.len() != usize::from(n)
    {
        out.push(reason(
            "solution_count_mismatch",
            format!(
                "the original problem has {n} real solution(s), this variant has {}",
                roots.len()
            ),
            format!(
                "Az eredeti feladatnak {n} valós megoldása van, ennek a változatnak {}.",
                roots.len()
            ),
        ));
    }
}

fn compare_root_sets(
    claims: &[Num],
    roots: &[Root],
    extraneous: &[Root],
    check: &dyn Fn(&Value) -> Option<FailReason>,
    out: &mut Out,
) {
    for c in claims {
        if roots.iter().any(|r| matches(c, &root_val(r))) {
            continue;
        }
        let at = fmt_value(&c.v);
        if extraneous.iter().any(|r| matches(c, &root_val(r))) {
            if let Some(r) = check(&c.v) {
                out.push(r);
            } else {
                out.push(reason(
                    "extraneous_root",
                    format!("{at} is an extraneous root: it does not satisfy the original equation"),
                    format!(
                        "A(z) {} hamis gyök: az eredeti egyenletnek nem megoldása.",
                        fmt_hu(&c.v)
                    ),
                ));
            }
            continue;
        }
        out.push(check(&c.v).unwrap_or_else(|| {
            reason(
                "wrong_solution",
                format!("{at} is not a solution of the equation"),
                format!("A(z) {} nem megoldása az egyenletnek.", fmt_hu(&c.v)),
            )
        }));
    }
    let missing: Vec<Value> = roots
        .iter()
        .filter(|r| !claims.iter().any(|c| matches(c, &root_val(r))))
        .map(root_val)
        .collect();
    if !missing.is_empty() {
        out.push(reason(
            "missing_solution",
            format!("the claimed solution set misses {}", fmt_list(&missing)),
            format!("A megadott megoldásból hiányzik: {}.", fmt_list_hu(&missing)),
        ));
    }
}

// ---------------------------------------------------------------------------------------------------------------
// linear_eq
// ---------------------------------------------------------------------------------------------------------------

fn linear_solution(p: &Json) -> Result<BigRational, FailReason> {
    let f = Fields::params(p);
    let (a, b, c, d) = (f.exact("a")?, f.exact("b")?, f.exact("c")?, f.exact("d")?);
    if a == c {
        return Err(reason(
            "no_unique_solution",
            "a = c, so the equation has no unique solution (identity or contradiction)",
            "Az egyenletnek nincs egyértelmű megoldása (azonosság vagy ellentmondás).",
        ));
    }
    Ok((d - b) / (a - c))
}

pub fn linear_eq(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let x = req!(linear_solution(p), out);
    let claim = req!(Fields::solution(s).num("x"), out);
    compare("x", &claim, &Value::Exact(x.clone()), out);
    root_invariants(&[Root::Exact(x)], inv, out);
}

pub fn derive_linear_eq(p: &Json) -> Invariants {
    match linear_solution(p) {
        Ok(x) => Invariants {
            integer_roots: x.is_integer(),
            rational_roots: true,
            real_solution_count: Some(1),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// quadratic_eq
// ---------------------------------------------------------------------------------------------------------------

struct Quad {
    roots: Vec<Root>,
}

fn quadratic(p: &Json) -> Result<Quad, FailReason> {
    let f = Fields::params(p);
    let (a, b, c) = (f.exact("a")?, f.exact("b")?, f.exact("c")?);
    if a.is_zero() {
        return Err(reason(
            "degenerate",
            "a = 0, so the equation is not quadratic",
            "A másodfokú tag együtthatója nulla, így az egyenlet nem másodfokú.",
        ));
    }
    let roots = Poly::new(vec![c, b, a]).real_roots();
    Ok(Quad { roots })
}

pub fn quadratic_eq(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let q = req!(quadratic(p), out);
    let claims = req!(Fields::solution(s).num_list("roots"), out);
    compare_root_sets(&claims, &q.roots, &[], &|_| None, out);
    root_invariants(&q.roots, inv, out);
}

pub fn derive_quadratic_eq(p: &Json) -> Invariants {
    match quadratic(p) {
        Ok(q) => {
            let all_exact = q.roots.iter().all(|r| matches!(r, Root::Exact(_)));
            Invariants {
                integer_roots: !q.roots.is_empty()
                    && q.roots
                        .iter()
                        .all(|r| matches!(r, Root::Exact(x) if x.is_integer())),
                rational_roots: !q.roots.is_empty() && all_exact,
                real_solution_count: u8::try_from(q.roots.len()).ok(),
                ..Invariants::default()
            }
        }
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// equation families given as LaTeX: rational_eq, sqrt_eq, abs_eq, exp_eq, log_eq
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EqKind {
    Rational,
    Sqrt,
    Abs,
    Exp,
    Log,
    Any,
}

fn mentions(e: &Expr, var: &str) -> bool {
    let mut vs = Vec::new();
    crate::eval::variables(e, &mut vs);
    vs.iter().any(|v| v == var)
}

fn has_shape(e: &Expr, var: &str, kind: EqKind) -> bool {
    let here = match (kind, e) {
        (EqKind::Rational, Expr::Div(_, d)) => mentions(d, var),
        (EqKind::Rational, Expr::Pow(b, x)) => {
            mentions(b, var) && matches!(&**x, Expr::Num(n) if n.is_negative())
        }
        (EqKind::Sqrt, Expr::Root(_, b)) => mentions(b, var),
        (EqKind::Sqrt, Expr::Pow(b, x)) => {
            mentions(b, var) && matches!(&**x, Expr::Num(n) if !n.is_integer())
        }
        (EqKind::Abs, Expr::Abs(a)) => mentions(a, var),
        (EqKind::Exp, Expr::Pow(_, x)) => mentions(x, var),
        (EqKind::Exp, Expr::Func { name, arg, .. }) => name == "exp" && mentions(arg, var),
        (EqKind::Log, Expr::Func { name, arg, base }) => {
            matches!(name.as_str(), "log" | "lg" | "ln")
                && (mentions(arg, var) || base.as_ref().is_some_and(|b| mentions(b, var)))
        }
        (EqKind::Any, _) => true,
        _ => false,
    };
    here || match e {
        Expr::Num(_) | Expr::Var(_) | Expr::Pi => false,
        Expr::Neg(x) | Expr::Abs(x) | Expr::Factorial(x) | Expr::Degrees(x) | Expr::Percent(x) => {
            has_shape(x, var, kind)
        }
        Expr::Add(a, b)
        | Expr::Sub(a, b)
        | Expr::Mul(a, b)
        | Expr::Div(a, b)
        | Expr::Pow(a, b)
        | Expr::Root(a, b)
        | Expr::Binom(a, b)
        | Expr::FuncPow(a, b) => has_shape(a, var, kind) || has_shape(b, var, kind),
        Expr::Func { base, arg, .. } => {
            has_shape(arg, var, kind) || base.as_ref().is_some_and(|b| has_shape(b, var, kind))
        }
    }
}

struct Parsed {
    lhs: Expr,
    rhs: Expr,
    var: String,
    sol: Solutions,
}

fn kind_name(kind: EqKind) -> (&'static str, &'static str) {
    match kind {
        EqKind::Rational => ("a fraction with the variable in a denominator", "törtes"),
        EqKind::Sqrt => ("a square root containing the variable", "négyzetgyökös"),
        EqKind::Abs => ("an absolute value containing the variable", "abszolútértékes"),
        EqKind::Exp => ("the variable in an exponent", "exponenciális"),
        EqKind::Log => ("a logarithm containing the variable", "logaritmikus"),
        EqKind::Any => ("", ""),
    }
}

fn parse_equation(p: &Json, kind: EqKind) -> Result<Parsed, FailReason> {
    let f = Fields::params(p);
    let eq = f.str("equation")?;
    let var = f
        .get("variable")
        .and_then(Json::as_str)
        .unwrap_or("x")
        .to_string();
    let rel = parse_relation(eq).map_err(|e| {
        reason(
            "invalid_params",
            format!("params.equation cannot be read as one equation `lhs = rhs`: {e}"),
            "A feladat egyenlete nem értelmezhető.",
        )
    })?;
    if rel.rel != Rel::Eq {
        return Err(reason(
            "invalid_params",
            "params.equation must contain exactly one `=` sign (no inequality)",
            "A feladat egyenlete nem értelmezhető.",
        ));
    }
    let both = Expr::Sub(Box::new(rel.lhs.clone()), Box::new(rel.rhs.clone()));
    let mut vars = Vec::new();
    crate::eval::variables(&both, &mut vars);
    if let Some(other) = vars.iter().find(|v| **v != var && v.as_str() != "e") {
        return Err(reason(
            "invalid_params",
            format!("params.equation contains the unknown symbol `{other}` besides the variable `{var}`"),
            "A feladat egyenletében ismeretlen betű szerepel.",
        ));
    }
    if kind != EqKind::Any && !has_shape(&both, &var, kind) {
        let (en, hu) = kind_name(kind);
        return Err(reason(
            "family_mismatch",
            format!("the equation does not contain {en}; it does not belong to this family"),
            format!("Az egyenlet nem {hu} egyenlet, így nem illik a feladattípushoz."),
        ));
    }
    let sol = solve(&rel.lhs, &rel.rhs, &var).map_err(|e| {
        reason(
            "unsolvable",
            format!("the equation could not be solved deterministically: {e}"),
            "Az egyenletet nem sikerült automatikusan megoldani.",
        )
    })?;
    Ok(Parsed {
        lhs: rel.lhs,
        rhs: rel.rhs,
        var,
        sol,
    })
}

pub fn equation_family(kind: EqKind, p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let parsed = req!(parse_equation(p, kind), out);
    if parsed.sol.infinite {
        out.push(reason(
            "infinite_solutions",
            "the equation is an identity on an interval (infinitely many solutions); choose parameters with a finite solution set",
            "Az egyenletnek végtelen sok megoldása van, ez nem felel meg az eredeti feladatnak.",
        ));
        return;
    }
    let claims = req!(Fields::solution(s).num_list("solutions"), out);
    let check = |v: &Value| -> Option<FailReason> {
        match check_root(&parsed.lhs, &parsed.rhs, &parsed.var, v) {
            Err(e) => Some(domain_reason(&e, &fmt_value(v))),
            Ok(_) => None,
        }
    };
    // a claim that satisfies the equation but was missed by an incomplete (numeric) method is still a solution
    let mut roots = parsed.sol.roots.clone();
    if !parsed.sol.complete {
        for c in &claims {
            if !roots.iter().any(|r| matches(c, &root_val(r)))
                && check_root(&parsed.lhs, &parsed.rhs, &parsed.var, &c.v).unwrap_or(false)
            {
                roots.push(match &c.v {
                    Value::Exact(q) => Root::Exact(q.clone()),
                    Value::Approx(f) => Root::Approx(*f),
                });
            }
        }
    }
    compare_root_sets(&claims, &roots, &parsed.sol.extraneous, &check, out);
    root_invariants(&roots, inv, out);
}

pub fn derive_equation(kind: EqKind, p: &Json) -> Invariants {
    match parse_equation(p, kind) {
        Ok(parsed) if !parsed.sol.infinite => {
            let roots = &parsed.sol.roots;
            Invariants {
                integer_roots: !roots.is_empty()
                    && roots
                        .iter()
                        .all(|r| matches!(r, Root::Exact(x) if x.is_integer())),
                rational_roots: !roots.is_empty() && roots.iter().all(|r| matches!(r, Root::Exact(_))),
                real_solution_count: if parsed.sol.complete || !roots.is_empty() {
                    u8::try_from(roots.len()).ok()
                } else {
                    None
                },
                ..Invariants::default()
            }
        }
        _ => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// linear_system_2x2
// ---------------------------------------------------------------------------------------------------------------

fn system(p: &Json) -> Result<(BigRational, BigRational), FailReason> {
    let f = Fields::params(p);
    let (a1, b1, c1) = (f.exact("a1")?, f.exact("b1")?, f.exact("c1")?);
    let (a2, b2, c2) = (f.exact("a2")?, f.exact("b2")?, f.exact("c2")?);
    let det = &a1 * &b2 - &a2 * &b1;
    if det.is_zero() {
        return Err(reason(
            "no_unique_solution",
            "the determinant a1*b2 - a2*b1 is 0, so the system has no unique solution",
            "Az egyenletrendszernek nincs egyértelmű megoldása.",
        ));
    }
    Ok(((&c1 * &b2 - &c2 * &b1) / &det, (&a1 * &c2 - &a2 * &c1) / det))
}

pub fn linear_system_2x2(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let (x, y) = req!(system(p), out);
    let f = Fields::solution(s);
    let cx = req!(f.num("x"), out);
    let cy = req!(f.num("y"), out);
    compare("x", &cx, &Value::Exact(x.clone()), out);
    compare("y", &cy, &Value::Exact(y.clone()), out);
    check_integer_answers(&[Value::Exact(x), Value::Exact(y)], inv, out);
}

pub fn derive_linear_system(p: &Json) -> Invariants {
    match system(p) {
        Ok((x, y)) => Invariants {
            integer_roots: x.is_integer() && y.is_integer(),
            rational_roots: true,
            real_solution_count: Some(1),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// inequalities
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Interval {
    lo: Option<Value>,
    lo_inc: bool,
    hi: Option<Value>,
    hi_inc: bool,
}

fn all_reals() -> Interval {
    Interval {
        lo: None,
        lo_inc: false,
        hi: None,
        hi_inc: false,
    }
}

fn fmt_intervals(v: &[Interval], hu: bool) -> String {
    if v.is_empty() {
        return if hu {
            "üres halmaz".into()
        } else {
            "empty set".into()
        };
    }
    let f = |x: &Value| if hu { fmt_hu(x) } else { fmt_value(x) };
    v.iter()
        .map(|i| {
            let lo = i.lo.as_ref().map_or("-∞".to_string(), f);
            let hi = i.hi.as_ref().map_or("+∞".to_string(), f);
            if hu {
                format!(
                    "{}{lo}; {hi}{}",
                    if i.lo_inc && i.lo.is_some() { "[" } else { "]" },
                    if i.hi_inc && i.hi.is_some() { "]" } else { "[" }
                )
            } else {
                format!(
                    "{}{lo}, {hi}{}",
                    if i.lo_inc && i.lo.is_some() { "[" } else { "(" },
                    if i.hi_inc && i.hi.is_some() { "]" } else { ")" }
                )
            }
        })
        .collect::<Vec<_>>()
        .join(if hu { " ∪ " } else { " U " })
}

fn parse_rel(p: &Json) -> Result<Rel, FailReason> {
    let f = Fields::params(p);
    match f.str("relation")?.trim() {
        "<" => Ok(Rel::Lt),
        "<=" | "≤" | "\\le" | "\\leq" => Ok(Rel::Le),
        ">" => Ok(Rel::Gt),
        ">=" | "≥" | "\\ge" | "\\geq" => Ok(Rel::Ge),
        _ => Err(f.missing("relation", "one of \"<\", \"<=\", \">\", \">=\"")),
    }
}

fn flip(r: Rel) -> Rel {
    match r {
        Rel::Lt => Rel::Gt,
        Rel::Le => Rel::Ge,
        Rel::Gt => Rel::Lt,
        Rel::Ge => Rel::Le,
        other => other,
    }
}

fn holds(rel: Rel, x: &BigRational) -> bool {
    match rel {
        Rel::Lt => x.is_negative(),
        Rel::Le => !x.is_positive(),
        Rel::Gt => x.is_positive(),
        Rel::Ge => !x.is_negative(),
        Rel::Eq => x.is_zero(),
        Rel::Neq => !x.is_zero(),
    }
}

fn ray(t: Value, rel: Rel) -> Interval {
    match rel {
        Rel::Lt | Rel::Le => Interval {
            lo: None,
            lo_inc: false,
            hi: Some(t),
            hi_inc: rel == Rel::Le,
        },
        _ => Interval {
            lo: Some(t),
            lo_inc: rel == Rel::Ge,
            hi: None,
            hi_inc: false,
        },
    }
}

fn linear_ineq(p: &Json) -> Result<(Vec<Interval>, Vec<Value>), FailReason> {
    let f = Fields::params(p);
    let (a, b, c, d) = (f.exact("a")?, f.exact("b")?, f.exact("c")?, f.exact("d")?);
    let rel = parse_rel(p)?;
    // (a - c) x REL (d - b)
    let k = &a - &c;
    let m = &d - &b;
    if k.is_zero() {
        // 0 REL m  ⇔  -m REL' 0
        let ok = holds(rel, &-m);
        return Ok((if ok { vec![all_reals()] } else { Vec::new() }, Vec::new()));
    }
    let t = m / &k;
    let rel = if k.is_negative() { flip(rel) } else { rel };
    Ok((vec![ray(Value::Exact(t.clone()), rel)], vec![Value::Exact(t)]))
}

fn quadratic_ineq(p: &Json) -> Result<(Vec<Interval>, Vec<Root>), FailReason> {
    let f = Fields::params(p);
    let (a, b, c) = (f.exact("a")?, f.exact("b")?, f.exact("c")?);
    if a.is_zero() {
        return Err(reason(
            "degenerate",
            "a = 0, so the inequality is not quadratic",
            "A másodfokú tag együtthatója nulla, így az egyenlőtlenség nem másodfokú.",
        ));
    }
    let mut rel = parse_rel(p)?;
    if a.is_negative() {
        rel = flip(rel);
    }
    let roots = Poly::new(vec![c, b, a]).real_roots();
    let v: Vec<Value> = roots.iter().map(root_val).collect();
    let iv = |lo: Option<Value>, lo_inc: bool, hi: Option<Value>, hi_inc: bool| Interval {
        lo,
        lo_inc,
        hi,
        hi_inc,
    };
    let set = match (v.as_slice(), rel) {
        ([], Rel::Gt | Rel::Ge) => vec![all_reals()],
        ([], _) => Vec::new(),
        ([r], Rel::Gt) => vec![
            iv(None, false, Some(r.clone()), false),
            iv(Some(r.clone()), false, None, false),
        ],
        ([_], Rel::Ge) => vec![all_reals()],
        ([_], Rel::Lt) => Vec::new(),
        ([r], _) => vec![iv(Some(r.clone()), true, Some(r.clone()), true)],
        ([r1, r2, ..], Rel::Lt) => vec![iv(Some(r1.clone()), false, Some(r2.clone()), false)],
        ([r1, r2, ..], Rel::Le) => vec![iv(Some(r1.clone()), true, Some(r2.clone()), true)],
        ([r1, r2, ..], Rel::Gt) => vec![
            iv(None, false, Some(r1.clone()), false),
            iv(Some(r2.clone()), false, None, false),
        ],
        ([r1, r2, ..], _) => vec![
            iv(None, false, Some(r1.clone()), true),
            iv(Some(r2.clone()), true, None, false),
        ],
    };
    Ok((set, roots))
}

/// A claimed interval: `(lower, lower_inclusive, upper, upper_inclusive)`.
type ClaimedInterval = (Option<Num>, bool, Option<Num>, bool);

fn parse_intervals(s: &Json) -> Result<Vec<ClaimedInterval>, FailReason> {
    let f = Fields::solution(s);
    let list = f.list("intervals")?;
    list.iter()
        .map(|i| {
            let g = Fields::solution(i);
            let lo = g.opt_num("lower")?;
            let hi = g.opt_num("upper")?;
            let lo_inc = g.get("lower_inclusive").and_then(Json::as_bool).unwrap_or(false);
            let hi_inc = g.get("upper_inclusive").and_then(Json::as_bool).unwrap_or(false);
            Ok((lo, lo_inc, hi, hi_inc))
        })
        .collect()
}

fn compare_intervals(claims: &[ClaimedInterval], truth: &[Interval], out: &mut Out) {
    let end_ok = |c: &Option<Num>, ci: bool, t: &Option<Value>, ti: bool| match (c, t) {
        (None, None) => true,
        (Some(c), Some(t)) => matches(c, t) && ci == ti,
        _ => false,
    };
    let mut sorted: Vec<&ClaimedInterval> = claims.iter().collect();
    sorted.sort_by(|a, b| {
        let fa = a.0.as_ref().map_or(f64::NEG_INFINITY, Num::f);
        let fb = b.0.as_ref().map_or(f64::NEG_INFINITY, Num::f);
        fa.total_cmp(&fb)
    });
    let ok = sorted.len() == truth.len()
        && sorted
            .iter()
            .zip(truth)
            .all(|(c, t)| end_ok(&c.0, c.1, &t.lo, t.lo_inc) && end_ok(&c.2, c.3, &t.hi, t.hi_inc));
    if !ok {
        out.push(reason(
            "interval_mismatch",
            format!(
                "the claimed solution set is wrong; the correct solution set is {}",
                fmt_intervals(truth, false)
            ),
            format!(
                "A megadott megoldáshalmaz hibás, a helyes megoldás: {}.",
                fmt_intervals(truth, true)
            ),
        ));
    }
}

pub fn inequality_linear(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let (set, bounds) = req!(linear_ineq(p), out);
    let claims = req!(parse_intervals(s), out);
    compare_intervals(&claims, &set, out);
    check_integer_answers(&bounds, inv, out);
}

pub fn derive_inequality_linear(p: &Json) -> Invariants {
    match linear_ineq(p) {
        Ok((_, b)) if !b.is_empty() => Invariants {
            integer_roots: b.iter().all(Value::is_integer),
            rational_roots: true,
            real_solution_count: Some(1),
            ..Invariants::default()
        },
        _ => Invariants::default(),
    }
}

pub fn inequality_quadratic(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let (set, roots) = req!(quadratic_ineq(p), out);
    let claims = req!(parse_intervals(s), out);
    compare_intervals(&claims, &set, out);
    root_invariants(&roots, inv, out);
}

pub fn derive_inequality_quadratic(p: &Json) -> Invariants {
    match quadratic_ineq(p) {
        Ok((_, roots)) => Invariants {
            integer_roots: !roots.is_empty()
                && roots
                    .iter()
                    .all(|r| matches!(r, Root::Exact(x) if x.is_integer())),
            rational_roots: !roots.is_empty() && roots.iter().all(|r| matches!(r, Root::Exact(_))),
            real_solution_count: u8::try_from(roots.len()).ok(),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// sequences and compound interest
// ---------------------------------------------------------------------------------------------------------------

struct Seq {
    an: Value,
    sn: Value,
}

fn seq_index(f: &Fields, field: &str) -> Result<i64, FailReason> {
    let n = f.int(field)?;
    if !(1..=100_000).contains(&n) {
        return Err(reason(
            "non_positive_index",
            format!("{field} must be a positive integer (got {n})"),
            "A sorozat tagjának sorszáma csak pozitív egész szám lehet.",
        ));
    }
    Ok(n)
}

fn seq_term(geometric: bool, a1: &BigRational, d: &BigRational, n: i64) -> Result<Value, FailReason> {
    if geometric {
        pow_value(&Value::Exact(d.clone()), &Value::int(n - 1))
            .and_then(|q| mul_value(&Value::Exact(a1.clone()), &q))
            .map_err(|e| {
                reason(
                    "evaluation_error",
                    format!("cannot compute the term: {e}"),
                    "A sorozat tagja nem számolható ki.",
                )
            })
    } else {
        Ok(Value::Exact(a1 + d * int_rat(n - 1)))
    }
}

fn sequence(geometric: bool, p: &Json) -> Result<Seq, FailReason> {
    let f = Fields::params(p);
    let a1 = f.exact("a1")?;
    let d = f.exact(if geometric { "q" } else { "d" })?;
    let n = seq_index(&f, "n")?;
    if geometric && d.is_zero() {
        return Err(reason(
            "degenerate",
            "the common ratio q must not be 0",
            "A mértani sorozat hányadosa nem lehet nulla.",
        ));
    }
    if geometric && a1.is_zero() {
        return Err(reason(
            "degenerate",
            "a1 must not be 0 in a geometric sequence",
            "A mértani sorozat első tagja nem lehet nulla.",
        ));
    }
    // given terms must agree with a1 and d/q
    if let Some(list) = f.get("known_terms").and_then(Json::as_array) {
        for t in list {
            let g = Fields::params(t);
            let k = seq_index(&g, "index")?;
            let v = g.num("value")?;
            let truth = seq_term(geometric, &a1, &d, k)?;
            if !matches(&v, &truth) {
                return Err(reason(
                    "known_term_mismatch",
                    format!(
                        "the given term a_{k} = {} contradicts a1 and the common {}: it should be {}",
                        fmt_value(&v.v),
                        if geometric { "ratio" } else { "difference" },
                        fmt_value(&truth)
                    ),
                    format!(
                        "A feladatban megadott {k}. tag ({}) nem illik a sorozathoz, helyesen {}.",
                        fmt_hu(&v.v),
                        fmt_hu(&truth)
                    ),
                ));
            }
        }
    }
    let an = seq_term(geometric, &a1, &d, n)?;
    let sn = if geometric {
        if d.is_one() {
            Value::Exact(&a1 * int_rat(n))
        } else {
            let qn = pow_value(&Value::Exact(d.clone()), &Value::int(n)).map_err(|e| {
                reason(
                    "evaluation_error",
                    e.to_string(),
                    "A sorozat összege nem számolható ki.",
                )
            })?;
            let num = mul_value(
                &Value::Exact(a1.clone()),
                &sub_value(&qn, &Value::int(1)).unwrap_or(Value::Approx(f64::NAN)),
            )
            .unwrap_or(Value::Approx(f64::NAN));
            div_value(&num, &Value::Exact(&d - BigRational::one())).unwrap_or(Value::Approx(f64::NAN))
        }
    } else {
        let Value::Exact(an_r) = &an else {
            return Err(reason("evaluation_error", "internal", "Hiba."));
        };
        Value::Exact(int_rat(n) * (&a1 + an_r) / int_rat(2))
    };
    Ok(Seq { an, sn })
}

pub fn sequence_family(geometric: bool, p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let seq = req!(sequence(geometric, p), out);
    let f = Fields::solution(s);
    let can = req!(f.num("an"), out);
    let csn = req!(f.num("sn"), out);
    compare("a_n", &can, &seq.an, out);
    compare("S_n", &csn, &seq.sn, out);
    check_integer_answers(&[seq.an, seq.sn], inv, out);
}

pub fn derive_sequence(geometric: bool, p: &Json) -> Invariants {
    match sequence(geometric, p) {
        Ok(seq) => Invariants {
            integer_roots: seq.an.is_integer() && seq.sn.is_integer(),
            rational_roots: seq.an.exact().is_some() && seq.sn.exact().is_some(),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

fn interest(p: &Json) -> Result<Value, FailReason> {
    let f = Fields::params(p);
    let principal = f.exact("principal")?;
    let rate = f.exact("rate_percent")?;
    let years = f.int("years")?;
    let m = match f.get("compounds_per_year") {
        None => 1,
        Some(_) => f.int("compounds_per_year")?,
    };
    if !principal.is_positive() {
        return Err(reason(
            "invalid_params",
            "principal must be positive",
            "A kezdőtőkének pozitívnak kell lennie.",
        ));
    }
    if rate <= int_rat(-100) {
        return Err(reason(
            "invalid_rate",
            "rate_percent must be greater than -100",
            "A kamatláb nem lehet -100% vagy annál kisebb.",
        ));
    }
    if !(0..=1000).contains(&years) || !(1..=366).contains(&m) {
        return Err(reason(
            "invalid_params",
            "years must be 0..1000 and compounds_per_year 1..366",
            "Az időtartam vagy a tőkésítések száma hibás.",
        ));
    }
    let factor = BigRational::one() + rate / (int_rat(100) * int_rat(m));
    pow_value(&Value::Exact(factor), &Value::int(years * m))
        .and_then(|g| mul_value(&Value::Exact(principal), &g))
        .map_err(|e| {
            reason(
                "evaluation_error",
                e.to_string(),
                "A kamatos kamat nem számolható ki.",
            )
        })
}

pub fn compound_interest(p: &Json, s: &Json, _inv: &Invariants, out: &mut Out) {
    let truth = req!(interest(p), out);
    let mut claim = req!(Fields::solution(s).num("final_amount"), out);
    if claim.exact().is_some_and(BigRational::is_integer) {
        claim.tol = claim.tol.max(0.5); // rounded to whole forints
    }
    compare("final_amount", &claim, &truth, out);
}

// ---------------------------------------------------------------------------------------------------------------
// triangle (general) and right triangle
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Tri {
    s: [f64; 3],
    a: [f64; 3],
}

impl Tri {
    fn area(&self) -> f64 {
        0.5 * self.s[0] * self.s[1] * self.a[2].to_radians().sin()
    }
}

fn is_special_angle(r: &BigRational) -> bool {
    let thirty = int_rat(30);
    let fortyfive = int_rat(45);
    (r / &thirty).is_integer() || (r / &fortyfive).is_integer()
}

/// Solves the triangle from the given parts (sides a,b,c opposite to angles α,β,γ in degrees).
fn solve_triangle(sides: [Option<f64>; 3], angles: [Option<f64>; 3]) -> Result<Vec<Tri>, FailReason> {
    let ns = sides.iter().flatten().count();
    let na = angles.iter().flatten().count();
    let mut ang = angles;
    if na == 2 {
        let sum: f64 = ang.iter().flatten().sum();
        for a in ang.iter_mut() {
            if a.is_none() {
                *a = Some(180.0 - sum);
            }
        }
    }
    let na = ang.iter().flatten().count();
    let from_angles_and_side = |ang: [f64; 3], k: usize, sk: f64| -> Tri {
        let ratio = sk / ang[k].to_radians().sin();
        Tri {
            s: [0, 1, 2].map(|i| ratio * ang[i].to_radians().sin()),
            a: ang,
        }
    };
    let angles_from_sides = |s: [f64; 3]| -> [f64; 3] {
        let ang = |x: f64, y: f64, z: f64| {
            ((y * y + z * z - x * x) / (2.0 * y * z))
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees()
        };
        [
            ang(s[0], s[1], s[2]),
            ang(s[1], s[2], s[0]),
            ang(s[2], s[0], s[1]),
        ]
    };
    if ns == 3 {
        let s = [
            sides[0].unwrap_or(0.0),
            sides[1].unwrap_or(0.0),
            sides[2].unwrap_or(0.0),
        ];
        return Ok(vec![Tri {
            s,
            a: angles_from_sides(s),
        }]);
    }
    if na == 3 && ns >= 1 {
        let a = [
            ang[0].unwrap_or(0.0),
            ang[1].unwrap_or(0.0),
            ang[2].unwrap_or(0.0),
        ];
        let k = (0..3).find(|&i| sides[i].is_some()).unwrap_or(0);
        return Ok(vec![from_angles_and_side(a, k, sides[k].unwrap_or(0.0))]);
    }
    if ns == 2 && na >= 1 {
        let missing = (0..3).find(|&i| sides[i].is_none()).unwrap_or(0);
        if let Some(g) = ang[missing] {
            // SAS: the given angle is between the two given sides
            let (i, j) = ((missing + 1) % 3, (missing + 2) % 3);
            let (x, y) = (sides[i].unwrap_or(0.0), sides[j].unwrap_or(0.0));
            let z = (x * x + y * y - 2.0 * x * y * g.to_radians().cos()).sqrt();
            let mut s = [0.0; 3];
            s[i] = x;
            s[j] = y;
            s[missing] = z;
            return Ok(vec![Tri {
                s,
                a: angles_from_sides(s),
            }]);
        }
        // SSA: angle opposite to a given side k, other given side j
        let k = (0..3)
            .find(|&i| sides[i].is_some() && ang[i].is_some())
            .unwrap_or(0);
        let j = (0..3).find(|&i| i != k && sides[i].is_some()).unwrap_or(0);
        let (sk, sj, ak) = (
            sides[k].unwrap_or(0.0),
            sides[j].unwrap_or(0.0),
            ang[k].unwrap_or(0.0),
        );
        let sin_j = sj * ak.to_radians().sin() / sk;
        if sin_j > 1.0 + 1e-12 {
            return Err(reason(
                "trig_domain",
                format!("no such triangle: the law of sines gives sin = {sin_j:.4} > 1"),
                "Ilyen háromszög nem létezik: a szinusztétel szerint egy szög szinusza 1-nél nagyobb lenne.",
            ));
        }
        let mut out = Vec::new();
        let base = sin_j.min(1.0).asin().to_degrees();
        for aj in [base, 180.0 - base] {
            if ak + aj < 180.0 - 1e-9 {
                let mut a = [0.0; 3];
                a[k] = ak;
                a[j] = aj;
                let m = 3 - k - j;
                a[m] = 180.0 - ak - aj;
                let t = from_angles_and_side(a, k, sk);
                if !out.iter().any(|o: &Tri| (o.a[j] - t.a[j]).abs() < 1e-9) {
                    out.push(t);
                }
            }
        }
        if out.is_empty() {
            return Err(reason(
                "angle_sum",
                "no such triangle: the angles would sum to at least 180°",
                "Ilyen háromszög nem létezik: a szögek összege legalább 180° lenne.",
            ));
        }
        return Ok(out);
    }
    Err(reason(
        "underdetermined",
        "the given parts do not determine the triangle (give 3 sides, or 2 sides and an angle, or 1 side and 2 angles)",
        "A megadott adatok nem határozzák meg egyértelműen a háromszöget.",
    ))
}

const SIDE_NAMES: [&str; 3] = ["a", "b", "c"];
const ANGLE_NAMES: [&str; 3] = ["alpha", "beta", "gamma"];

pub fn triangle(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let f = Fields::params(p);
    let mut sides: [Option<Num>; 3] = [None, None, None];
    let mut angles: [Option<Num>; 3] = [None, None, None];
    for i in 0..3 {
        sides[i] = req!(f.opt_num(SIDE_NAMES[i]), out);
        angles[i] = req!(f.opt_num(ANGLE_NAMES[i]), out);
    }
    let before = out.len();
    for (i, sd) in sides.iter().enumerate() {
        if let Some(v) = sd
            && v.v.signum() <= 0
        {
            out.push(reason(
                "non_positive_side",
                format!("side {} = {} must be positive", SIDE_NAMES[i], fmt_value(&v.v)),
                "A háromszög oldalhossza csak pozitív szám lehet.",
            ));
        }
    }
    for (i, an) in angles.iter().enumerate() {
        if let Some(v) = an
            && (v.f() <= 0.0 || v.f() >= 180.0)
        {
            out.push(reason(
                "angle_range",
                format!(
                    "angle {} = {}° must be strictly between 0° and 180°",
                    ANGLE_NAMES[i],
                    fmt_value(&v.v)
                ),
                "A háromszög szöge csak 0° és 180° közötti lehet.",
            ));
        }
    }
    if out.len() > before {
        return;
    }
    // strict triangle inequality (exact when possible)
    if let [Some(a), Some(b), Some(c)] = &sides {
        let vals = [&a.v, &b.v, &c.v];
        for k in 0..3 {
            let (x, y, z) = (vals[(k + 1) % 3], vals[(k + 2) % 3], vals[k]);
            let sum = add_value(x, y).unwrap_or(Value::Approx(f64::NAN));
            let ok = match (&sum, z) {
                (Value::Exact(s), Value::Exact(zz)) => s > zz,
                _ => sum.to_f64() > z.to_f64() + 1e-12,
            };
            if !ok {
                out.push(reason(
                    "triangle_inequality",
                    format!(
                        "the triangle inequality fails: {} + {} must be greater than {} ({} + {} <= {})",
                        SIDE_NAMES[(k + 1) % 3], SIDE_NAMES[(k + 2) % 3], SIDE_NAMES[k],
                        fmt_value(x), fmt_value(y), fmt_value(z)
                    ),
                    format!(
                        "A háromszög-egyenlőtlenség nem teljesül ({} + {} ≤ {}), ilyen háromszög nem létezik.",
                        fmt_hu(x), fmt_hu(y), fmt_hu(z)
                    ),
                ));
                return;
            }
        }
    }
    // angle sum
    let given: Vec<&Num> = angles.iter().flatten().collect();
    if given.len() >= 2 {
        let sum = given
            .iter()
            .fold(Value::int(0), |acc, a| add_value(&acc, &a.v).unwrap_or(acc));
        let bad = if given.len() == 3 {
            !sum.approx_eq(&Value::int(180))
        } else {
            sum.to_f64() >= 180.0 - 1e-9
        };
        if bad {
            out.push(reason(
                "angle_sum",
                format!(
                    "the given angles sum to {}°, but the angles of a triangle sum to exactly 180°",
                    fmt_value(&sum)
                ),
                format!(
                    "A megadott szögek összege {}°, pedig a háromszög szögeinek összege 180°.",
                    fmt_hu(&sum)
                ),
            ));
            return;
        }
    }
    if inv.special_angles {
        for (i, an) in angles.iter().enumerate() {
            if let Some(v) = an
                && !v.exact().is_some_and(is_special_angle)
            {
                out.push(reason(
                        "special_angle",
                        format!("the original uses special angles (multiples of 30° or 45°), but {} = {}° is not one", ANGLE_NAMES[i], fmt_value(&v.v)),
                        "Az eredeti feladat nevezetes szögekkel dolgozik (30° vagy 45° többszörösei), ez a változat nem.",
                    ));
            }
        }
    }
    let tris = req!(
        solve_triangle(
            sides.clone().map(|o| o.map(|n| n.f())),
            angles.clone().map(|o| o.map(|n| n.f()))
        ),
        out
    );
    // claimed full triangle
    let g = Fields::solution(s);
    let mut claimed_s: Vec<Num> = Vec::new();
    let mut claimed_a: Vec<Num> = Vec::new();
    for i in 0..3 {
        claimed_s.push(req!(g.num(SIDE_NAMES[i]), out));
        claimed_a.push(req!(g.num(ANGLE_NAMES[i]), out));
    }
    let claimed_area = req!(g.opt_num("area"), out);
    let close = |c: &Num, t: f64| (c.f() - t).abs() <= c.tol.max(1e-6 * t.abs().max(1.0)) + 1e-9;
    let fits = |t: &Tri| {
        (0..3).all(|i| close(&claimed_s[i], t.s[i]) && close(&claimed_a[i], t.a[i]))
            && claimed_area.as_ref().is_none_or(|ar| close(ar, t.area()))
    };
    if !tris.iter().any(fits) {
        let t = tris[0];
        let mut diffs = Vec::new();
        for i in 0..3 {
            if !close(&claimed_s[i], t.s[i]) {
                diffs.push(format!("{} should be {:.4}", SIDE_NAMES[i], t.s[i]));
            }
            if !close(&claimed_a[i], t.a[i]) {
                diffs.push(format!("{} should be {:.4}°", ANGLE_NAMES[i], t.a[i]));
            }
        }
        if let Some(ar) = &claimed_area
            && !close(ar, t.area())
        {
            diffs.push(format!("area should be {:.4}", t.area()));
        }
        out.push(reason(
            "inconsistent_triangle",
            format!(
                "the claimed triangle does not match the one determined by the given data: {}",
                diffs.join("; ")
            ),
            "A megadott megoldás nem egyezik a feladat adataiból kiszámolt háromszöggel.",
        ));
    }
}

pub fn derive_triangle(p: &Json) -> Invariants {
    let f = Fields::params(p);
    let angles: Vec<Num> = ANGLE_NAMES
        .iter()
        .filter_map(|n| f.opt_num(n).ok().flatten())
        .collect();
    Invariants {
        special_angles: !angles.is_empty() && angles.iter().all(|a| a.exact().is_some_and(is_special_angle)),
        ..Invariants::default()
    }
}

fn sqrt_value(v: &Value) -> Value {
    match v {
        Value::Exact(r) if !r.is_negative() => {
            exact_root(r, 2).map_or(Value::Approx(rat_to_f64(r).sqrt()), Value::Exact)
        }
        other => Value::Approx(other.to_f64().max(0.0).sqrt()),
    }
}

fn right_triangle_sides(p: &Json) -> Result<[Value; 3], FailReason> {
    let f = Fields::params(p);
    let a = f.opt_num("leg_a")?;
    let b = f.opt_num("leg_b")?;
    let c = f.opt_num("hypotenuse")?;
    for (name, v) in [("leg_a", &a), ("leg_b", &b), ("hypotenuse", &c)] {
        if let Some(v) = v
            && v.v.signum() <= 0
        {
            return Err(reason(
                "non_positive_side",
                format!("{name} must be positive"),
                "A háromszög oldalhossza csak pozitív szám lehet.",
            ));
        }
    }
    let sq = |v: &Value| mul_value(v, v).unwrap_or(Value::Approx(f64::NAN));
    let longest = || {
        reason(
            "hypotenuse_not_longest",
            "the hypotenuse must be longer than each leg",
            "Az átfogónak hosszabbnak kell lennie mindkét befogónál.",
        )
    };
    match (a, b, c) {
        (Some(a), Some(b), None) => {
            let c = sqrt_value(&add_value(&sq(&a.v), &sq(&b.v)).unwrap_or(Value::Approx(f64::NAN)));
            Ok([a.v, b.v, c])
        }
        (Some(a), None, Some(c)) => {
            let d = sub_value(&sq(&c.v), &sq(&a.v)).unwrap_or(Value::Approx(f64::NAN));
            if d.signum() <= 0 {
                return Err(longest());
            }
            Ok([a.v, sqrt_value(&d), c.v])
        }
        (None, Some(b), Some(c)) => {
            let d = sub_value(&sq(&c.v), &sq(&b.v)).unwrap_or(Value::Approx(f64::NAN));
            if d.signum() <= 0 {
                return Err(longest());
            }
            Ok([sqrt_value(&d), b.v, c.v])
        }
        (Some(a), Some(b), Some(c)) => {
            let lhs = add_value(&sq(&a.v), &sq(&b.v)).unwrap_or(Value::Approx(f64::NAN));
            if !lhs.approx_eq(&sq(&c.v)) {
                return Err(reason(
                    "pythagoras",
                    format!(
                        "leg_a² + leg_b² = {} but hypotenuse² = {}",
                        fmt_value(&lhs),
                        fmt_value(&sq(&c.v))
                    ),
                    "A megadott oldalak nem teljesítik Pitagorasz tételét.",
                ));
            }
            Ok([a.v, b.v, c.v])
        }
        _ => Err(reason(
            "underdetermined",
            "exactly two of leg_a, leg_b, hypotenuse must be given",
            "A derékszögű háromszögnek pontosan két oldalát kell megadni.",
        )),
    }
}

pub fn right_triangle(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let sides = req!(right_triangle_sides(p), out);
    let g = Fields::solution(s);
    for (i, name) in ["leg_a", "leg_b", "hypotenuse"].iter().enumerate() {
        let c = req!(g.num(name), out);
        compare(name, &c, &sides[i], out);
    }
    if let Some(ar) = req!(g.opt_num("area"), out) {
        let area = div_value(
            &mul_value(&sides[0], &sides[1]).unwrap_or(Value::Approx(f64::NAN)),
            &Value::int(2),
        )
        .unwrap_or(Value::Approx(f64::NAN));
        compare("area", &ar, &area, out);
    }
    check_integer_answers(&sides, inv, out);
}

pub fn derive_right_triangle(p: &Json) -> Invariants {
    match right_triangle_sides(p) {
        Ok(s) => Invariants {
            integer_roots: s.iter().all(Value::is_integer),
            rational_roots: s.iter().all(|v| v.exact().is_some()),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// solids
// ---------------------------------------------------------------------------------------------------------------

fn solid_values(p: &Json) -> Result<(Value, Value), FailReason> {
    let f = Fields::params(p);
    let shape = f.str("shape")?;
    let dim = |name: &str| -> Result<Value, FailReason> {
        let v = f.num(name)?.v;
        if v.signum() <= 0 {
            return Err(reason(
                "non_positive_dimension",
                format!("{name} = {} must be positive", fmt_value(&v)),
                "A test minden méretének pozitívnak kell lennie.",
            ));
        }
        Ok(v)
    };
    let m = |a: &Value, b: &Value| mul_value(a, b).unwrap_or(Value::Approx(f64::NAN));
    let ad = |a: &Value, b: &Value| add_value(a, b).unwrap_or(Value::Approx(f64::NAN));
    let k = |n: i64, d: i64| Value::Exact(rat(n, d));
    let pi = Value::Approx(std::f64::consts::PI);
    Ok(match shape {
        "cube" => {
            let a = dim("a")?;
            (m(&m(&a, &a), &a), m(&k(6, 1), &m(&a, &a)))
        }
        "cuboid" => {
            let (a, b, c) = (dim("a")?, dim("b")?, dim("c")?);
            let surf = m(&k(2, 1), &ad(&ad(&m(&a, &b), &m(&b, &c)), &m(&c, &a)));
            (m(&m(&a, &b), &c), surf)
        }
        "cylinder" => {
            let (r, h) = (dim("r")?, dim("h")?);
            (
                m(&m(&pi, &m(&r, &r)), &h),
                m(&m(&k(2, 1), &m(&pi, &r)), &ad(&r, &h)),
            )
        }
        "cone" => {
            let (r, h) = (dim("r")?, dim("h")?);
            let l = sqrt_value(&ad(&m(&r, &r), &m(&h, &h)));
            (
                m(&k(1, 3), &m(&m(&pi, &m(&r, &r)), &h)),
                m(&m(&pi, &r), &ad(&r, &l)),
            )
        }
        "sphere" => {
            let r = dim("r")?;
            (
                m(&k(4, 3), &m(&pi, &m(&m(&r, &r), &r))),
                m(&k(4, 1), &m(&pi, &m(&r, &r))),
            )
        }
        "square_pyramid" => {
            let (a, h) = (dim("a")?, dim("h")?);
            let half = m(&a, &k(1, 2));
            let slant = sqrt_value(&ad(&m(&h, &h), &m(&half, &half)));
            (
                m(&k(1, 3), &m(&m(&a, &a), &h)),
                ad(&m(&a, &a), &m(&m(&k(2, 1), &a), &slant)),
            )
        }
        "triangular_prism" => {
            let (a, h) = (dim("a")?, dim("h")?);
            let base = m(&Value::Approx(3f64.sqrt() / 4.0), &m(&a, &a));
            (m(&base, &h), ad(&m(&k(2, 1), &base), &m(&k(3, 1), &m(&a, &h))))
        }
        other => {
            return Err(reason(
                "unknown_shape",
                format!(
                    "shape `{other}` is not supported (use cube, cuboid, cylinder, cone, sphere, square_pyramid, triangular_prism)"
                ),
                "Ez a testtípus nem ellenőrizhető automatikusan.",
            ));
        }
    })
}

pub fn solid(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let (v, a) = req!(solid_values(p), out);
    let g = Fields::solution(s);
    let cv = req!(g.num("volume"), out);
    let ca = req!(g.num("surface"), out);
    compare("volume", &cv, &v, out);
    compare("surface", &ca, &a, out);
    if inv.integer_roots {
        check_integer_answers(&[v, a], inv, out);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// word problems with discrete quantities
// ---------------------------------------------------------------------------------------------------------------

struct Quantity {
    label: String,
    expr: Expr,
    discrete: bool,
}

fn word_model(p: &Json) -> Result<(Parsed, Vec<Quantity>), FailReason> {
    let parsed = parse_equation(p, EqKind::Any)?;
    let f = Fields::params(p);
    let mut qs = Vec::new();
    for q in f.list("quantities")? {
        let g = Fields::params(q);
        let label = g.get("label").and_then(Json::as_str).unwrap_or("?").to_string();
        let expr = crate::eval::parse_expr(g.str("expression")?).map_err(|e| {
            reason(
                "invalid_params",
                format!("quantity `{label}`: expression cannot be read: {e}"),
                "A feladat egyik mennyisége nem értelmezhető.",
            )
        })?;
        let discrete = g.get("discrete").and_then(Json::as_bool).unwrap_or(true);
        qs.push(Quantity {
            label,
            expr,
            discrete,
        });
    }
    Ok((parsed, qs))
}

pub fn word_integer(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let (parsed, qs) = req!(word_model(p), out);
    if inv.positive_integer_quantities && !qs.iter().any(|q| q.discrete) {
        out.push(reason(
            "invariant_mismatch",
            "the original problem counts discrete objects (people, coins, …) but this variant marks no quantity as discrete",
            "Az eredeti feladatban darabszámok szerepelnek, ebben a változatban nem.",
        ));
    }
    let g = Fields::solution(s);
    let claim = req!(g.num("variable_value"), out);
    let root = parsed
        .sol
        .roots
        .iter()
        .find(|r| matches(&claim, &root_val(r)))
        .cloned();
    let root = match root {
        Some(r) => root_val(&r),
        None if check_root(&parsed.lhs, &parsed.rhs, &parsed.var, &claim.v).unwrap_or(false) => {
            claim.v.clone()
        }
        None => {
            let sols: Vec<Value> = parsed.sol.roots.iter().map(root_val).collect();
            out.push(reason(
                "wrong_solution",
                format!(
                    "{} = {} does not satisfy the model equation; its solutions are {}",
                    parsed.var,
                    fmt_value(&claim.v),
                    fmt_list(&sols)
                ),
                format!(
                    "A megadott érték ({}) nem megoldása a feladat egyenletének.",
                    fmt_hu(&claim.v)
                ),
            ));
            return;
        }
    };
    check_integer_answers(std::slice::from_ref(&root), inv, out);
    let env = Env::from([(parsed.var.clone(), root.clone())]);
    let claimed_q = g
        .get("quantities")
        .and_then(Json::as_array)
        .cloned()
        .unwrap_or_default();
    for (k, q) in qs.iter().enumerate() {
        let val = match crate::eval::eval(&q.expr, &env) {
            Ok(v) => v,
            Err(e) => {
                out.push(domain_reason(
                    &e,
                    &format!("{} = {}", parsed.var, fmt_value(&root)),
                ));
                continue;
            }
        };
        if q.discrete {
            if val.signum() <= 0 {
                out.push(reason(
                    "non_positive_quantity",
                    format!(
                        "the discrete quantity `{}` = {} must be a positive integer",
                        q.label,
                        fmt_value(&val)
                    ),
                    format!(
                        "A(z) „{}” mennyiség értéke {}, pedig csak pozitív egész szám lehet.",
                        q.label,
                        fmt_hu(&val)
                    ),
                ));
            } else if !val.is_integer() {
                out.push(reason(
                    "non_integer_quantity",
                    format!(
                        "the discrete quantity `{}` = {} must be a whole number",
                        q.label,
                        fmt_value(&val)
                    ),
                    format!(
                        "A(z) „{}” mennyiség értéke {}, pedig csak egész szám lehet.",
                        q.label,
                        fmt_hu(&val)
                    ),
                ));
            }
        }
        if let Some(c) = claimed_q.get(k).and_then(parse_num)
            && !matches(&c, &val)
        {
            out.push(reason(
                "quantity_mismatch",
                format!(
                    "claimed `{}` = {} but the model gives {}",
                    q.label,
                    fmt_value(&c.v),
                    fmt_value(&val)
                ),
                format!(
                    "A(z) „{}” megadott értéke ({}) hibás, helyesen {}.",
                    q.label,
                    fmt_hu(&c.v),
                    fmt_hu(&val)
                ),
            ));
        }
    }
}

pub fn derive_word_integer(p: &Json) -> Invariants {
    match word_model(p) {
        Ok((parsed, qs)) => Invariants {
            positive_integer_quantities: qs.iter().any(|q| q.discrete),
            integer_roots: parsed.sol.roots.len() == 1
                && matches!(&parsed.sol.roots[0], Root::Exact(x) if x.is_integer()),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// probability and statistics
// ---------------------------------------------------------------------------------------------------------------

fn count(f: &Fields, field: &str) -> Result<BigInt, FailReason> {
    let v = f.num(field)?;
    match v.exact() {
        Some(r) if r.is_integer() && !r.is_negative() => Ok(r.to_integer()),
        _ => Err(reason(
            "invalid_params",
            format!(
                "{field} must evaluate to a non-negative integer (got {})",
                fmt_value(&v.v)
            ),
            "Az esetek száma csak nemnegatív egész szám lehet.",
        )),
    }
}

pub fn probability_classic(p: &Json, s: &Json, _inv: &Invariants, out: &mut Out) {
    let f = Fields::params(p);
    let fav = req!(count(&f, "favorable"), out);
    let tot = req!(count(&f, "total"), out);
    if tot.is_zero() {
        out.push(reason(
            "probability_range",
            "total must be positive",
            "Az összes eset száma nem lehet nulla.",
        ));
        return;
    }
    if fav > tot {
        out.push(reason(
            "favorable_exceeds_total",
            format!("favorable outcomes ({fav}) exceed the total number of outcomes ({tot})"),
            format!("A kedvező esetek száma ({fav}) nagyobb az összes eset számánál ({tot})."),
        ));
        return;
    }
    let truth = Value::Exact(BigRational::new(fav, tot));
    let claim = match Fields::solution(s)
        .get("probability")
        .and_then(|v| parse_num_ext(v, true))
    {
        Some(c) => c,
        None => {
            out.push(
                Fields::solution(s)
                    .missing("probability", "a number such as \"3/8\", \"0.375\" or \"37.5%\""),
            );
            return;
        }
    };
    if claim.f() < 0.0 || claim.f() > 1.0 {
        out.push(reason(
            "probability_range",
            format!("a probability must lie in [0, 1], got {}", fmt_value(&claim.v)),
            "A valószínűség csak 0 és 1 közötti szám lehet.",
        ));
        return;
    }
    compare("probability", &claim, &truth, out);
}

fn stats(p: &Json) -> Result<(Value, Value, Vec<Value>, Value, bool), FailReason> {
    let f = Fields::params(p);
    let data = f.num_list("data")?;
    if data.is_empty() {
        return Err(reason(
            "empty_dataset",
            "the dataset is empty",
            "Az adatsor üres.",
        ));
    }
    let n = i64::try_from(data.len()).unwrap_or(i64::MAX);
    let vals: Vec<Value> = data.iter().map(|d| d.v.clone()).collect();
    let sum = vals
        .iter()
        .fold(Value::int(0), |a, v| add_value(&a, v).unwrap_or(a));
    let mean = div_value(&sum, &Value::int(n)).unwrap_or(Value::Approx(f64::NAN));
    let mut sorted = vals.clone();
    sorted.sort_by(|a, b| match (a, b) {
        (Value::Exact(x), Value::Exact(y)) => x.cmp(y),
        _ => a.to_f64().total_cmp(&b.to_f64()),
    });
    let len = sorted.len();
    let median = if len % 2 == 1 {
        sorted[len / 2].clone()
    } else {
        div_value(
            &add_value(&sorted[len / 2 - 1], &sorted[len / 2]).unwrap_or(Value::Approx(f64::NAN)),
            &Value::int(2),
        )
        .unwrap_or(Value::Approx(f64::NAN))
    };
    let mut freq: Vec<(Value, usize)> = Vec::new();
    for v in &sorted {
        match freq.iter_mut().find(|(x, _)| x.approx_eq(v)) {
            Some(e) => e.1 += 1,
            None => freq.push((v.clone(), 1)),
        }
    }
    let maxf = freq.iter().map(|e| e.1).max().unwrap_or(0);
    let all_equal = freq.iter().all(|e| e.1 == maxf) && freq.len() > 1;
    let modes: Vec<Value> = freq.iter().filter(|e| e.1 == maxf).map(|e| e.0.clone()).collect();
    let var = vals.iter().fold(Value::int(0), |a, v| {
        let d = sub_value(v, &mean).unwrap_or(Value::Approx(f64::NAN));
        add_value(&a, &mul_value(&d, &d).unwrap_or(Value::Approx(f64::NAN))).unwrap_or(a)
    });
    let var = div_value(&var, &Value::int(n)).unwrap_or(Value::Approx(f64::NAN));
    Ok((mean, median, modes, sqrt_value(&var), all_equal))
}

pub fn statistics_dataset(p: &Json, s: &Json, inv: &Invariants, out: &mut Out) {
    let (mean, median, modes, sd, all_equal) = req!(stats(p), out);
    let g = Fields::solution(s);
    let cm = req!(g.num("mean"), out);
    let cmed = req!(g.num("median"), out);
    let cmodes = req!(g.num_list("modes"), out);
    let csd = req!(g.num("std_dev"), out);
    compare("mean", &cm, &mean, out);
    compare("median", &cmed, &median, out);
    compare("std_dev (population standard deviation)", &csd, &sd, out);
    let modes_ok = (cmodes.len() == modes.len()
        && cmodes.iter().all(|c| modes.iter().any(|m| matches(c, m))))
        || (all_equal && cmodes.is_empty());
    if !modes_ok {
        out.push(reason(
            "wrong_value",
            format!("claimed modes are wrong; the mode(s): {}", fmt_list(&modes)),
            format!("A megadott módusz hibás, helyesen: {}.", fmt_list_hu(&modes)),
        ));
    }
    check_integer_answers(&[mean], inv, out);
}

pub fn derive_statistics(p: &Json) -> Invariants {
    match stats(p) {
        Ok((mean, median, ..)) => Invariants {
            integer_roots: mean.is_integer() && median.is_integer(),
            ..Invariants::default()
        },
        Err(_) => Invariants::default(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// generic: substitution-only check
// ---------------------------------------------------------------------------------------------------------------

/// Hard failures found by substituting the claimed solutions (if the params carry an equation).
pub fn generic(p: &Json, s: &Json, out: &mut Out) {
    if p.get("equation").and_then(Json::as_str).is_none() {
        return;
    }
    let Some(list) = s.get("solutions").and_then(Json::as_array) else {
        return;
    };
    let Ok(rel) = parse_relation(p.get("equation").and_then(Json::as_str).unwrap_or("")) else {
        return;
    };
    if rel.rel != Rel::Eq {
        return;
    }
    let var = p.get("variable").and_then(Json::as_str).unwrap_or("x");
    for c in list.iter().filter_map(parse_num) {
        match check_root(&rel.lhs, &rel.rhs, var, &c.v) {
            Ok(true) => {}
            Ok(false) => out.push(reason(
                "wrong_solution",
                format!("{} is not a solution of the equation", fmt_value(&c.v)),
                format!("A(z) {} nem megoldása az egyenletnek.", fmt_hu(&c.v)),
            )),
            Err(e) => out.push(domain_reason(&e, &fmt_value(&c.v))),
        }
    }
}

/// Collects the absolute values of every number in `params` (and inside LaTeX strings) for the magnitude metric.
pub fn magnitudes(v: &Json, out: &mut Vec<f64>) {
    match v {
        Json::Number(n) => out.push(n.as_f64().unwrap_or(0.0).abs()),
        Json::String(s) => {
            if let Some(r) = crate::eval::parse_rational(s) {
                out.push(rat_to_f64(&r).abs());
            } else {
                fn walk(row: &[crate::ast::Node], out: &mut Vec<f64>) {
                    for n in row {
                        if let crate::ast::Kind::Number(l) = &n.kind {
                            let s = format!("{}.{}", l.int, l.frac.clone().unwrap_or_default());
                            out.push(s.trim_end_matches('.').parse::<f64>().unwrap_or(0.0));
                        }
                        match &n.kind {
                            crate::ast::Kind::Frac { num, den, .. } => {
                                walk(num, out);
                                walk(den, out);
                            }
                            crate::ast::Kind::Scripts { base, sub, sup } => {
                                walk(std::slice::from_ref(base), out);
                                if let Some(r) = sub {
                                    walk(r, out);
                                }
                                if let Some(r) = sup {
                                    walk(r, out);
                                }
                            }
                            crate::ast::Kind::Sqrt { body, .. }
                            | crate::ast::Kind::Group(body)
                            | crate::ast::Kind::Fenced { body, .. } => walk(body, out),
                            _ => {}
                        }
                    }
                }
                walk(&crate::parse_normalized(s), out);
            }
        }
        Json::Array(a) => a.iter().for_each(|x| magnitudes(x, out)),
        Json::Object(o) => o.values().for_each(|x| magnitudes(x, out)),
        _ => {}
    }
}

/// Whether `params` contains non-integer numbers (fractions / decimals make a problem harder).
pub fn has_fractions(v: &Json) -> bool {
    match v {
        Json::Number(n) => !n.is_i64() && !n.is_u64(),
        Json::String(s) => {
            crate::eval::parse_rational(s).is_some_and(|r| !r.is_integer())
                || s.contains("\\frac")
                || s.contains('/')
        }
        Json::Array(a) => a.iter().any(has_fractions),
        Json::Object(o) => o.values().any(has_fractions),
        _ => false,
    }
}

pub fn extra_steps(family: &str, p: &Json) -> u8 {
    match family {
        "quadratic_eq" => quadratic(p).map_or(0, |q| {
            u8::from(q.roots.iter().any(|r| matches!(r, Root::Approx(_))))
        }),
        "rational_eq" | "sqrt_eq" | "abs_eq" | "log_eq" | "exp_eq" => {
            let kind = match family {
                "rational_eq" => EqKind::Rational,
                "sqrt_eq" => EqKind::Sqrt,
                "abs_eq" => EqKind::Abs,
                "log_eq" => EqKind::Log,
                _ => EqKind::Exp,
            };
            parse_equation(p, kind).map_or(0, |e| {
                u8::from(!e.sol.extraneous.is_empty()) + u8::from(e.sol.roots.len() > 1)
            })
        }
        "triangle" => {
            let f = Fields::params(p);
            let ns = SIDE_NAMES.iter().filter(|n| f.get(n).is_some()).count();
            u8::from(ns < 3)
        }
        _ => 0,
    }
}
