//! Single-variable equation solver used by the verifier.
//!
//! * rational equations → numerator roots, minus values where a denominator vanishes (exact);
//! * absolute values → case split on the sign of every `|A|`, each case solved exactly, then checked;
//! * one square-root radicand → written as `A + B·√P = 0`, squared to `A² − B²P = 0`, candidates checked in the
//!   original (extraneous roots are reported separately);
//! * anything else (exponentials, logarithms, several radicands) → sign-change scan on `[-1000, 1000]` with bisection
//!   and rational snapping; such results are marked `complete = false`.

use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

use crate::eval::{Env, EvalError, Expr, Value, eval, rat, rat_to_f64};
use crate::poly::{Poly, RatFunc, Root, to_ratfunc};

/// The solution set of an equation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Solutions {
    /// Distinct real solutions, ascending.
    pub roots: Vec<Root>,
    /// Candidates produced by the method but rejected (vanishing denominator, negative radicand, failed check).
    pub extraneous: Vec<Root>,
    /// The equation holds on a whole interval (identity) — not a finite solution set.
    pub infinite: bool,
    /// `true` when the method is exhaustive (exact algebra); `false` for the numeric scan.
    pub complete: bool,
}

pub fn root_value(r: &Root) -> Value {
    match r {
        Root::Exact(q) => Value::Exact(q.clone()),
        Root::Approx(f) => Value::Approx(*f),
    }
}

fn env_with(var: &str, v: Value) -> Env {
    Env::from([(var.to_string(), v)])
}

/// Checks a candidate in the original equation. `Ok(true)` = solution, `Ok(false)` = not equal, `Err` = domain error.
pub fn check_root(lhs: &Expr, rhs: &Expr, var: &str, v: &Value) -> Result<bool, EvalError> {
    let env = env_with(var, v.clone());
    let l = eval(lhs, &env)?;
    let r = eval(rhs, &env)?;
    Ok(match (&l, &r, v) {
        (Value::Exact(a), Value::Exact(b), _) => a == b,
        _ => {
            let (a, b) = (l.to_f64(), r.to_f64());
            let tol = if matches!(v, Value::Approx(_)) { 1e-7 } else { 1e-9 };
            (a - b).abs() <= tol * a.abs().max(b.abs()).max(1.0)
        }
    })
}

/// Solves `lhs = rhs` for `var`.
pub fn solve(lhs: &Expr, rhs: &Expr, var: &str) -> Result<Solutions, EvalError> {
    let f = Expr::Sub(Box::new(lhs.clone()), Box::new(rhs.clone()));
    let mut candidates: Vec<Root>;
    let mut complete = true;
    let mut infinite = false;
    if let Ok(rf) = to_ratfunc(&f, var) {
        if rf.num.is_zero() {
            return Ok(Solutions {
                infinite: true,
                complete: true,
                ..Solutions::default()
            });
        }
        return Ok(from_ratfunc(&rf));
    }
    let abs_args = collect(&f, &|e| match e {
        Expr::Abs(a) => Some((**a).clone()),
        _ => None,
    });
    let radicands = collect(&f, &|e| match e {
        Expr::Root(i, b) if **i == Expr::Num(rat(2, 1)) => Some((**b).clone()),
        _ => None,
    });
    if !abs_args.is_empty() && abs_args.len() <= 4 && radicands.is_empty() {
        candidates = Vec::new();
        for mask in 0..(1u32 << abs_args.len()) {
            let signs: Vec<bool> = (0..abs_args.len()).map(|k| mask & (1 << k) == 0).collect();
            let g = replace_abs(&f, &abs_args, &signs);
            match to_ratfunc(&g, var) {
                Ok(rf) if rf.num.is_zero() => infinite = true,
                Ok(rf) => {
                    for r in from_ratfunc(&rf).roots {
                        let v = root_value(&r);
                        let consistent = abs_args.iter().zip(&signs).all(|(a, &pos)| {
                            eval(a, &env_with(var, v.clone()))
                                .is_ok_and(|x| if pos { x.signum() >= 0 } else { x.signum() <= 0 })
                        });
                        if consistent {
                            candidates.push(r);
                        }
                    }
                }
                Err(_) => {
                    complete = false;
                    candidates.extend(numeric_roots(&f, var));
                }
            }
        }
    } else if radicands.len() == 1 && abs_args.is_empty() {
        let p_expr = &radicands[0];
        match to_ratfunc(p_expr, var).and_then(|p| to_rad(&f, var, p_expr, &p).map(|r| (r, p))) {
            Ok((rad, p)) => {
                // A + B√P = 0 → A² − B²P = 0
                let sq = rad.a.mul(&rad.a).sub(&rad.b.mul(&rad.b).mul(&p));
                if sq.num.is_zero() {
                    infinite = true;
                    candidates = Vec::new();
                } else {
                    candidates = sq.num.real_roots();
                }
            }
            Err(_) => {
                complete = false;
                candidates = numeric_roots(&f, var);
            }
        }
    } else {
        complete = false;
        candidates = numeric_roots(&f, var);
    }
    let mut roots = Vec::new();
    let mut extraneous = Vec::new();
    for c in candidates {
        let ok = check_root(lhs, rhs, var, &root_value(&c)).unwrap_or(false);
        let list = if ok { &mut roots } else { &mut extraneous };
        if !list.iter().any(|r: &Root| same_root(r, &c)) {
            list.push(c);
        }
    }
    roots.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
    extraneous.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
    Ok(Solutions {
        roots,
        extraneous,
        infinite,
        complete,
    })
}

pub fn same_root(a: &Root, b: &Root) -> bool {
    match (a, b) {
        (Root::Exact(x), Root::Exact(y)) => x == y,
        _ => {
            let (x, y) = (a.to_f64(), b.to_f64());
            (x - y).abs() <= 1e-7 * x.abs().max(y.abs()).max(1.0)
        }
    }
}

fn from_ratfunc(rf: &RatFunc) -> Solutions {
    let mut roots = Vec::new();
    let mut extraneous = Vec::new();
    for r in rf.num.real_roots() {
        let bad = match &r {
            Root::Exact(q) => rf.excluded(q),
            Root::Approx(f) => rf.excluded_f64(*f),
        };
        if bad { extraneous.push(r) } else { roots.push(r) }
    }
    Solutions {
        roots,
        extraneous,
        infinite: false,
        complete: true,
    }
}

fn collect(e: &Expr, pick: &dyn Fn(&Expr) -> Option<Expr>) -> Vec<Expr> {
    fn walk(e: &Expr, pick: &dyn Fn(&Expr) -> Option<Expr>, out: &mut Vec<Expr>) {
        if let Some(x) = pick(e)
            && !out.contains(&x)
        {
            out.push(x);
        }
        match e {
            Expr::Num(_) | Expr::Var(_) | Expr::Pi => {}
            Expr::Neg(x) | Expr::Abs(x) | Expr::Factorial(x) | Expr::Degrees(x) | Expr::Percent(x) => {
                walk(x, pick, out)
            }
            Expr::Add(a, b)
            | Expr::Sub(a, b)
            | Expr::Mul(a, b)
            | Expr::Div(a, b)
            | Expr::Pow(a, b)
            | Expr::Root(a, b)
            | Expr::Binom(a, b)
            | Expr::FuncPow(a, b) => {
                walk(a, pick, out);
                walk(b, pick, out);
            }
            Expr::Func { base, arg, .. } => {
                if let Some(b) = base {
                    walk(b, pick, out);
                }
                walk(arg, pick, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(e, pick, &mut out);
    out
}

fn replace_abs(e: &Expr, args: &[Expr], signs: &[bool]) -> Expr {
    let r = |x: &Expr| Box::new(replace_abs(x, args, signs));
    match e {
        Expr::Abs(a) => {
            let inner = replace_abs(a, args, signs);
            match args.iter().position(|x| x == &**a) {
                Some(k) if !signs[k] => Expr::Neg(Box::new(inner)),
                _ => inner,
            }
        }
        Expr::Neg(x) => Expr::Neg(r(x)),
        Expr::Add(a, b) => Expr::Add(r(a), r(b)),
        Expr::Sub(a, b) => Expr::Sub(r(a), r(b)),
        Expr::Mul(a, b) => Expr::Mul(r(a), r(b)),
        Expr::Div(a, b) => Expr::Div(r(a), r(b)),
        Expr::Pow(a, b) => Expr::Pow(r(a), r(b)),
        other => other.clone(),
    }
}

/// `a + b·√p` with rational-function components.
struct Rad {
    a: RatFunc,
    b: RatFunc,
}

fn rf_zero() -> RatFunc {
    RatFunc::poly(Poly::zero())
}

fn to_rad(e: &Expr, var: &str, p_expr: &Expr, p: &RatFunc) -> Result<Rad, EvalError> {
    let plain = |rf: RatFunc| Rad { a: rf, b: rf_zero() };
    Ok(match e {
        Expr::Root(i, body) if **i == Expr::Num(rat(2, 1)) && **body == *p_expr => Rad {
            a: rf_zero(),
            b: RatFunc::poly(Poly::constant(BigRational::one())),
        },
        Expr::Neg(x) => {
            let r = to_rad(x, var, p_expr, p)?;
            Rad {
                a: r.a.neg(),
                b: r.b.neg(),
            }
        }
        Expr::Add(x, y) | Expr::Sub(x, y) => {
            let (r1, r2) = (to_rad(x, var, p_expr, p)?, to_rad(y, var, p_expr, p)?);
            if matches!(e, Expr::Add(..)) {
                Rad {
                    a: r1.a.add(&r2.a),
                    b: r1.b.add(&r2.b),
                }
            } else {
                Rad {
                    a: r1.a.sub(&r2.a),
                    b: r1.b.sub(&r2.b),
                }
            }
        }
        Expr::Mul(x, y) => {
            let (r1, r2) = (to_rad(x, var, p_expr, p)?, to_rad(y, var, p_expr, p)?);
            mul_rad(&r1, &r2, p)
        }
        Expr::Div(x, y) => {
            let (r1, r2) = (to_rad(x, var, p_expr, p)?, to_rad(y, var, p_expr, p)?);
            if r2.b.num.is_zero() {
                Rad {
                    a: r1.a.div(&r2.a)?,
                    b: r1.b.div(&r2.a)?,
                }
            } else {
                let conj = Rad {
                    a: r2.a.clone(),
                    b: r2.b.neg(),
                };
                let num = mul_rad(&r1, &conj, p);
                let den = r2.a.mul(&r2.a).sub(&r2.b.mul(&r2.b).mul(p));
                Rad {
                    a: num.a.div(&den)?,
                    b: num.b.div(&den)?,
                }
            }
        }
        Expr::Pow(base, exp) => {
            let Expr::Num(n) = &**exp else {
                return Err(EvalError::Unsupported("power".into()));
            };
            if !n.is_integer() || n.is_negative() || *n > rat(32, 1) {
                return Err(EvalError::Unsupported("power".into()));
            }
            let r = to_rad(base, var, p_expr, p)?;
            let mut acc = plain(RatFunc::poly(Poly::constant(BigRational::one())));
            let mut k = n.clone();
            while !k.is_zero() {
                acc = mul_rad(&acc, &r, p);
                k -= BigRational::one();
            }
            acc
        }
        other => plain(to_ratfunc(other, var)?),
    })
}

fn mul_rad(x: &Rad, y: &Rad, p: &RatFunc) -> Rad {
    Rad {
        a: x.a.mul(&y.a).add(&x.b.mul(&y.b).mul(p)),
        b: x.a.mul(&y.b).add(&x.b.mul(&y.a)),
    }
}

/// Sign-change scan with bisection; snaps roots to nearby small-denominator rationals when exact.
pub fn numeric_roots(f: &Expr, var: &str) -> Vec<Root> {
    let eval_at = |x: f64| -> Option<f64> {
        eval(f, &env_with(var, Value::Approx(x)))
            .ok()
            .map(|v| v.to_f64())
            .filter(|v| v.is_finite())
    };
    let n = 8000;
    let tmax = 1000f64.asinh();
    let xs: Vec<f64> = (0..=n)
        .map(|i| (-tmax + 2.0 * tmax * f64::from(i) / f64::from(n)).sinh())
        .collect();
    let mut found: Vec<f64> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for &x in &xs {
        let Some(y) = eval_at(x) else {
            prev = None;
            continue;
        };
        if y == 0.0 {
            found.push(x);
        } else if let Some((px, py)) = prev
            && py != 0.0
            && py.signum() != y.signum()
        {
            let (mut lo, mut hi, mut flo) = (px, x, py);
            let mut ok = true;
            for _ in 0..100 {
                let mid = 0.5 * (lo + hi);
                let Some(fm) = eval_at(mid) else {
                    ok = false;
                    break;
                };
                if fm == 0.0 {
                    lo = mid;
                    hi = mid;
                    break;
                }
                if fm.signum() == flo.signum() {
                    lo = mid;
                    flo = fm;
                } else {
                    hi = mid;
                }
            }
            let mid = 0.5 * (lo + hi);
            // reject poles: the residual must be tiny
            if ok && eval_at(mid).is_some_and(|v| v.abs() < 1e-6 * (1.0 + py.abs().min(y.abs()))) {
                found.push(mid);
            }
        }
        prev = Some((x, y));
    }
    found.sort_by(f64::total_cmp);
    found.dedup_by(|a, b| (*a - *b).abs() < 1e-7 * a.abs().max(1.0));
    found.into_iter().map(|x| snap_root(f, var, x)).collect()
}

fn snap_root(f: &Expr, var: &str, x: f64) -> Root {
    for q in 1..=12i64 {
        let pf = (x * q as f64).round();
        if (x * q as f64 - pf).abs() > 1e-6 * q as f64 || pf.abs() > 1e12 {
            continue;
        }
        let cand = rat(pf as i64, q);
        if (rat_to_f64(&cand) - x).abs() > 1e-6 * x.abs().max(1.0) {
            continue;
        }
        // exact zero, or (for transcendental terms that stay approximate) a residual at rounding level
        let hit = match eval(f, &env_with(var, Value::Exact(cand.clone()))) {
            Ok(Value::Exact(v)) => v.is_zero(),
            Ok(Value::Approx(v)) => v.abs() < 1e-12,
            Err(_) => false,
        };
        if hit {
            return Root::Exact(cand);
        }
    }
    Root::Approx(x)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::eval::parse_relation;

    fn sol(s: &str) -> Solutions {
        let r = parse_relation(s).unwrap();
        solve(&r.lhs, &r.rhs, "x").unwrap()
    }

    fn exact(v: &[(i64, i64)]) -> Vec<Root> {
        v.iter().map(|&(n, d)| Root::Exact(rat(n, d))).collect()
    }

    #[test]
    fn rational_equations() {
        assert_eq!(sol("x^2 - 5x + 6 = 0").roots, exact(&[(2, 1), (3, 1)]));
        let s = sol("\\frac{x}{x-2} = \\frac{2}{x-2}");
        assert!(s.roots.is_empty());
        let s = sol("\\frac{x^2}{x-2} = \\frac{4}{x-2}");
        assert_eq!(s.roots, exact(&[(-2, 1)]));
        let r = parse_relation("\\frac{x^2}{x-2} = \\frac{4}{x-2}").unwrap();
        assert!(check_root(&r.lhs, &r.rhs, "x", &Value::int(2)).is_err());
        assert!(sol("2(x+1) = 2x + 2").infinite);
    }

    #[test]
    fn sqrt_and_abs() {
        let s = sol("\\sqrt{x+3} = x - 3");
        assert_eq!(s.roots, exact(&[(6, 1)]));
        assert_eq!(s.extraneous, exact(&[(1, 1)]));
        assert_eq!(sol("|2x - 1| = 5").roots, exact(&[(-2, 1), (3, 1)]));
        assert!(sol("|x| = -1").roots.is_empty());
        assert_eq!(sol("\\sqrt{2x+1} = 3").roots, exact(&[(4, 1)]));
    }

    #[test]
    fn transcendental() {
        let s = sol("2^{x+1} = 16");
        assert_eq!(s.roots, exact(&[(3, 1)]));
        assert!(!s.complete);
        assert_eq!(sol("\\log_2(x+1) = 3").roots, exact(&[(7, 1)]));
        assert_eq!(sol("\\lg x + \\lg(x - 3) = 1").roots, exact(&[(5, 1)]));
        assert_eq!(
            sol("3^{2x} - 4 \\cdot 3^x + 3 = 0").roots,
            exact(&[(0, 1), (1, 1)])
        );
    }
}
