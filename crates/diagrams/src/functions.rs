//! Function families: evaluation, domains and Hungarian formula labels.

use std::f64::consts::E;

use crate::num::{hu, hu_or_pi, is_one, is_zero};
use crate::{DiagramError, Domain, FunctionFamily, Piece};

const MAX_PIECES: usize = 6;
const MAX_THROUGH: usize = 30;

/// Bounds of a domain (`±∞` for a missing end).
pub fn domain_bounds(d: &Domain) -> (f64, f64) {
    (
        d.from.map_or(f64::NEG_INFINITY, |e| e.value),
        d.to.map_or(f64::INFINITY, |e| e.value),
    )
}

/// True when `x` lies in the domain, honouring open ends.
pub fn in_domain(d: &Domain, x: f64) -> bool {
    let lo_ok = d
        .from
        .is_none_or(|e| if e.closed { x >= e.value } else { x > e.value });
    let hi_ok =
        d.to.is_none_or(|e| if e.closed { x <= e.value } else { x < e.value });
    lo_ok && hi_ok
}

pub fn validate_domain(d: &Domain) -> Result<(), DiagramError> {
    let (lo, hi) = domain_bounds(d);
    let finite_ends = d.from.is_none_or(|e| e.value.is_finite()) && d.to.is_none_or(|e| e.value.is_finite());
    if !finite_ends || hi <= lo {
        return Err(DiagramError::InvalidRange);
    }
    Ok(())
}

/// Fritsch–Carlson slopes of the monotone cubic through `pts` (x strictly increasing).
fn monotone_slopes(pts: &[[f64; 2]]) -> Vec<f64> {
    let n = pts.len();
    let d: Vec<f64> = pts
        .windows(2)
        .map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]))
        .collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 {
            0.0
        } else {
            let (w1, w2) = (
                2.0 * (pts[i + 1][0] - pts[i][0]) + (pts[i][0] - pts[i - 1][0]),
                (pts[i + 1][0] - pts[i][0]) + 2.0 * (pts[i][0] - pts[i - 1][0]),
            );
            (w1 + w2) / (w1 / d[i - 1] + w2 / d[i])
        };
    }
    for i in 0..n - 1 {
        if d[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        }
    }
    m
}

fn through(pts: &[[f64; 2]], smooth: bool, x: f64) -> Option<f64> {
    let n = pts.len();
    if n < 2 || x < pts[0][0] || x > pts[n - 1][0] {
        return None;
    }
    let i = pts.windows(2).position(|w| x <= w[1][0]).unwrap_or(n - 2);
    let ([x0, y0], [x1, y1]) = (pts[i], pts[i + 1]);
    let h = x1 - x0;
    let t = (x - x0) / h;
    if !smooth {
        return Some(y0 + (y1 - y0) * t);
    }
    let m = monotone_slopes(pts);
    let (t2, t3) = (t * t, t * t * t);
    Some(
        (2.0 * t3 - 3.0 * t2 + 1.0) * y0
            + (t3 - 2.0 * t2 + t) * h * m[i]
            + (-2.0 * t3 + 3.0 * t2) * y1
            + (t3 - t2) * h * m[i + 1],
    )
}

pub fn validate(f: &FunctionFamily) -> Result<(), DiagramError> {
    use FunctionFamily::*;
    let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
    let ok = match f {
        Piecewise { pieces } => {
            if pieces.is_empty() || pieces.len() > MAX_PIECES {
                return Err(DiagramError::InvalidCount);
            }
            for piece in pieces {
                if matches!(piece.family, Piecewise { .. }) {
                    return Err(DiagramError::InvalidCount);
                }
                validate(&piece.family)?;
                validate_domain(&piece.domain)?;
            }
            // The pieces of a function must not overlap; touching ends may share a point only if at most one
            // of them is closed.
            let mut order: Vec<&Piece> = pieces.iter().collect();
            order.sort_by(|a, b| domain_bounds(&a.domain).0.total_cmp(&domain_bounds(&b.domain).0));
            for w in order.windows(2) {
                let (a_hi, b_lo) = (domain_bounds(&w[0].domain).1, domain_bounds(&w[1].domain).0);
                let both_closed =
                    w[0].domain.to.is_some_and(|e| e.closed) && w[1].domain.from.is_some_and(|e| e.closed);
                if a_hi > b_lo || (a_hi == b_lo && both_closed) {
                    return Err(DiagramError::InvalidRange);
                }
            }
            true
        }
        ThroughPoints { points, .. } => {
            if points.len() < 2 || points.len() > MAX_THROUGH {
                return Err(DiagramError::InvalidCount);
            }
            points.iter().all(|q| finite(q)) && points.windows(2).all(|w| w[1][0] > w[0][0])
        }
        _ => true,
    };
    let ok = ok
        && match *f {
            Linear { m, b } => finite(&[m, b]),
            Quadratic { a, b, c } => finite(&[a, b, c]),
            Sqrt { a, h, k } | Abs { a, h, k } | Reciprocal { a, h, k } => finite(&[a, h, k]),
            Sin { a, b, c, d } | Cos { a, b, c, d } => finite(&[a, b, c, d]),
            Exp { base, a, h, k } | Log { base, a, h, k } => {
                finite(&[base, a, h, k]) && base > 0.0 && (base - 1.0).abs() > 1e-12
            }
            Piecewise { .. } | ThroughPoints { .. } => true,
        };
    if ok {
        Ok(())
    } else {
        Err(DiagramError::InvalidDimension)
    }
}

/// Value at `x` (`None` outside the domain).
pub fn eval(f: &FunctionFamily, x: f64) -> Option<f64> {
    use FunctionFamily::*;
    let y = match f {
        Piecewise { pieces } => {
            let piece = pieces.iter().find(|p| in_domain(&p.domain, x))?;
            return eval(&piece.family, x);
        }
        ThroughPoints { points, smooth } => through(points, *smooth, x)?,
        _ => return eval_basic(f, x),
    };
    y.is_finite().then_some(y)
}

fn eval_basic(f: &FunctionFamily, x: f64) -> Option<f64> {
    use FunctionFamily::*;
    let y = match *f {
        Linear { m, b } => m * x + b,
        Quadratic { a, b, c } => (a * x + b) * x + c,
        Sqrt { a, h, k } => {
            let t = x - h;
            if t < -1e-12 {
                return None;
            }
            a * t.max(0.0).sqrt() + k
        }
        Abs { a, h, k } => a * (x - h).abs() + k,
        Reciprocal { a, h, k } => {
            let t = x - h;
            if t == 0.0 {
                return None;
            }
            a / t + k
        }
        Sin { a, b, c, d } => a * (b * (x - c)).sin() + d,
        Cos { a, b, c, d } => a * (b * (x - c)).cos() + d,
        Exp { base, a, h, k } => a * base.powf(x - h) + k,
        Log { base, a, h, k } => {
            let t = x - h;
            if t <= 0.0 {
                return None;
            }
            a * t.ln() / base.ln() + k
        }
        Piecewise { .. } | ThroughPoints { .. } => return None,
    };
    y.is_finite().then_some(y)
}

/// Sampling intervals inside `[x0, x1]`, nudged away from asymptotes so the curve leaves the `[y0, y1]` box there.
pub fn intervals(f: &FunctionFamily, x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<(f64, f64)> {
    use FunctionFamily::*;
    let big = 4.0 * (y0.abs() + y1.abs() + (y1 - y0) + 1.0);
    let mut out = Vec::new();
    let mut push = |a: f64, b: f64| {
        let (a, b) = (a.max(x0), b.min(x1));
        if b > a {
            out.push((a, b));
        }
    };
    match f {
        Piecewise { pieces } => {
            for piece in pieces {
                let (lo, hi) = domain_bounds(&piece.domain);
                for (a, b) in intervals(&piece.family, x0.max(lo), x1.min(hi), y0, y1) {
                    push(a, b);
                }
            }
            return out;
        }
        ThroughPoints { points, .. } => {
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                push(first[0], last[0]);
            }
            return out;
        }
        _ => {}
    }
    match *f {
        Sqrt { h, .. } => push(h, x1),
        Reciprocal { a, h, k } => {
            let delta = ((a.abs()) / (big + k.abs())).max(1e-9 * (x1 - x0));
            push(x0, h - delta);
            push(h + delta, x1);
        }
        Log { base, a, h, k } => {
            let t = if a == 0.0 {
                1e-9
            } else {
                (-(big + k.abs()) * base.ln().abs() / a.abs()).exp().max(1e-12)
            };
            push(h + t, x1);
        }
        _ => push(x0, x1),
    }
    out
}

/// Joins signed terms: `[(neg, body)]` → `2x − 3`, `−x² + 1`.
fn join_terms(terms: &[(bool, String)]) -> String {
    let mut s = String::new();
    for (neg, body) in terms {
        if s.is_empty() {
            if *neg {
                s.push('−');
            }
        } else {
            s.push_str(if *neg { " − " } else { " + " });
        }
        s.push_str(body);
    }
    if s.is_empty() { "0".to_owned() } else { s }
}

/// `coef·var` term (no `1x`, `0` dropped).
fn term(coef: f64, var: &str) -> Option<(bool, String)> {
    if is_zero(coef) {
        return None;
    }
    let mag = coef.abs();
    let body = if var.is_empty() {
        hu(mag)
    } else if is_one(mag) {
        var.to_owned()
    } else {
        format!("{}{var}", hu(mag))
    };
    Some((coef < 0.0, body))
}

/// `x − h` (or `x` when `h = 0`).
fn shifted(h: f64) -> String {
    join_terms(
        &[term(1.0, "x"), term(-h, "")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>(),
    )
}

/// `x` or `(x − h)` for use as a function argument / denominator.
fn arg(h: f64) -> String {
    if is_zero(h) {
        "x".to_owned()
    } else {
        format!("({})", shifted(h))
    }
}

/// `a·core + k` with coefficient simplification; `space` puts a space after the coefficient (`2 sin x`).
fn scaled(a: f64, core: &str, k: f64, space: bool) -> String {
    let mut terms = Vec::new();
    if !is_zero(a) {
        let mag = a.abs();
        let body = if is_one(mag) {
            core.to_owned()
        } else if space {
            format!("{} {core}", hu(mag))
        } else {
            format!("{}{core}", hu(mag))
        };
        terms.push((a < 0.0, body));
    }
    terms.extend(term(k, ""));
    join_terms(&terms)
}

fn trig(name: &str, a: f64, b: f64, c: f64, d: f64) -> String {
    let mut terms: Vec<(bool, String)> = term(b, "x").into_iter().collect();
    let shift = -b * c;
    if !is_zero(shift) {
        terms.push((shift < 0.0, hu_or_pi(shift.abs())));
    }
    let inner = join_terms(&terms);
    let core = if inner == "0" {
        format!("{name} 0")
    } else if !inner.contains(' ') && !inner.starts_with('−') {
        format!("{name} {inner}")
    } else {
        format!("{name}({inner})")
    };
    scaled(a, &core, d, true)
}

fn base_str(base: f64) -> String {
    if (base - E).abs() < 1e-9 {
        "e".to_owned()
    } else {
        hu(base)
    }
}

/// Right-hand side of the formula with label markup (`^{…}`, `_{…}`), Hungarian notation.
pub fn formula_rhs(f: &FunctionFamily) -> String {
    use FunctionFamily::*;
    match *f {
        Linear { m, b } => join_terms(
            &[term(m, "x"), term(b, "")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
        ),
        Quadratic { a, b, c } => join_terms(
            &[term(a, "x²"), term(b, "x"), term(c, "")]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
        ),
        Sqrt { a, h, k } => {
            let core = if is_zero(h) {
                "√x".to_owned()
            } else {
                format!("√({})", shifted(h))
            };
            scaled(a, &core, k, false)
        }
        Abs { a, h, k } => scaled(a, &format!("|{}|", shifted(h)), k, false),
        Reciprocal { a, h, k } => {
            let mut terms = Vec::new();
            if !is_zero(a) {
                terms.push((a < 0.0, format!("{}/{}", hu(a.abs()), arg(h))));
            }
            terms.extend(term(k, ""));
            join_terms(&terms)
        }
        Sin { a, b, c, d } => trig("sin", a, b, c, d),
        Cos { a, b, c, d } => trig("cos", a, b, c, d),
        Exp { base, a, h, k } => {
            let power = format!("{}^{{{}}}", base_str(base), shifted(h));
            if is_zero(a) || is_one(a.abs()) {
                scaled(a, &power, k, false)
            } else {
                let mut terms = vec![(a < 0.0, format!("{} · {power}", hu(a.abs())))];
                terms.extend(term(k, ""));
                join_terms(&terms)
            }
        }
        Log { base, a, h, k } => {
            let name = if (base - 10.0).abs() < 1e-12 {
                "lg".to_owned()
            } else if (base - E).abs() < 1e-9 {
                "ln".to_owned()
            } else {
                format!("log_{{{}}}", hu(base))
            };
            let core = if is_zero(h) {
                format!("{name} x")
            } else {
                format!("{name}({})", shifted(h))
            };
            scaled(a, &core, k, true)
        }
        // Shown by name only (the pieces / points are in the task text).
        Piecewise { .. } | ThroughPoints { .. } => String::new(),
    }
}

/// Full label: `f(x) = 2x − 3` (or `y = …` without a name).
pub fn formula(name: &str, f: &FunctionFamily) -> String {
    let name = name.trim();
    if matches!(
        f,
        FunctionFamily::Piecewise { .. } | FunctionFamily::ThroughPoints { .. }
    ) {
        return name.to_owned();
    }
    if name.is_empty() {
        format!("y = {}", formula_rhs(f))
    } else {
        format!("{name}(x) = {}", formula_rhs(f))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FunctionFamily::*;

    #[test]
    fn monotone_cubic_has_no_fake_extrema() {
        let pts = vec![[0.0, 0.0], [1.0, 2.0], [2.0, 2.0], [3.0, 5.0], [4.0, 1.0]];
        let f = ThroughPoints {
            points: pts.clone(),
            smooth: true,
        };
        for w in pts.windows(2) {
            let (lo, hi) = (w[0][1].min(w[1][1]), w[0][1].max(w[1][1]));
            for i in 0..=50 {
                let x = w[0][0] + (w[1][0] - w[0][0]) * f64::from(i) / 50.0;
                let y = eval(&f, x).expect("inside");
                assert!(
                    y >= lo - 1e-9 && y <= hi + 1e-9,
                    "x = {x}: {y} outside [{lo}; {hi}]"
                );
            }
        }
        for q in &pts {
            assert!((eval(&f, q[0]).expect("node") - q[1]).abs() < 1e-12);
        }
        assert_eq!(eval(&f, 4.5), None);
        let broken = ThroughPoints {
            points: pts,
            smooth: false,
        };
        assert_eq!(eval(&broken, 0.5), Some(1.0));
    }

    #[test]
    fn overlapping_pieces_are_rejected() {
        let d = |a: f64, ac: bool, b: f64, bc: bool| crate::Domain {
            from: Some(crate::Endpoint { value: a, closed: ac }),
            to: Some(crate::Endpoint { value: b, closed: bc }),
        };
        let pw = |d1, d2| Piecewise {
            pieces: vec![
                crate::Piece {
                    family: Linear { m: 1.0, b: 0.0 },
                    domain: d1,
                },
                crate::Piece {
                    family: Linear { m: 0.0, b: 5.0 },
                    domain: d2,
                },
            ],
        };
        // [0; 2] and [1; 3] overlap on [1; 2]; listed in either order.
        assert!(validate(&pw(d(0.0, true, 2.0, true), d(1.0, true, 3.0, true))).is_err());
        assert!(validate(&pw(d(1.0, true, 3.0, true), d(0.0, true, 2.0, true))).is_err());
        // Both closed at the shared end: two values at x = 2.
        assert!(validate(&pw(d(0.0, true, 2.0, true), d(2.0, true, 3.0, true))).is_err());
        // One open end: fine.
        assert!(validate(&pw(d(0.0, true, 2.0, false), d(2.0, true, 3.0, true))).is_ok());
        assert!(validate(&pw(d(0.0, true, 2.0, true), d(2.0, false, 3.0, true))).is_ok());
    }

    #[test]
    fn piecewise_honours_open_ends() {
        let d = |a: f64, ac: bool, b: f64, bc: bool| crate::Domain {
            from: Some(crate::Endpoint { value: a, closed: ac }),
            to: Some(crate::Endpoint { value: b, closed: bc }),
        };
        let f = Piecewise {
            pieces: vec![
                crate::Piece {
                    family: Linear { m: 1.0, b: 0.0 },
                    domain: d(-2.0, true, 1.0, false),
                },
                crate::Piece {
                    family: Linear { m: 0.0, b: 5.0 },
                    domain: d(1.0, true, 3.0, true),
                },
            ],
        };
        assert_eq!(eval(&f, 0.5), Some(0.5));
        assert_eq!(eval(&f, 1.0), Some(5.0));
        assert_eq!(eval(&f, -3.0), None);
        assert_eq!(
            intervals(&f, -10.0, 10.0, -10.0, 10.0),
            vec![(-2.0, 1.0), (1.0, 3.0)]
        );
        assert_eq!(formula("f", &f), "f");
        assert!(validate(&f).is_ok());
    }

    #[test]
    fn formula_labels() {
        assert_eq!(formula("f", &Linear { m: 2.0, b: -3.0 }), "f(x) = 2x − 3");
        assert_eq!(formula("f", &Linear { m: 0.5, b: 0.0 }), "f(x) = 0,5x");
        assert_eq!(formula("f", &Linear { m: -1.0, b: 1.0 }), "f(x) = −x + 1");
        assert_eq!(formula("f", &Linear { m: 0.0, b: -2.0 }), "f(x) = −2");
        assert_eq!(
            formula(
                "g",
                &Quadratic {
                    a: 1.0,
                    b: 0.0,
                    c: -4.0
                }
            ),
            "g(x) = x² − 4"
        );
        assert_eq!(
            formula(
                "g",
                &Quadratic {
                    a: -2.0,
                    b: 1.0,
                    c: 0.0
                }
            ),
            "g(x) = −2x² + x"
        );
        assert_eq!(
            formula(
                "h",
                &Sqrt {
                    a: 1.0,
                    h: 1.0,
                    k: 0.0
                }
            ),
            "h(x) = √(x − 1)"
        );
        assert_eq!(
            formula(
                "h",
                &Sqrt {
                    a: 2.0,
                    h: 0.0,
                    k: -1.0
                }
            ),
            "h(x) = 2√x − 1"
        );
        assert_eq!(
            formula(
                "f",
                &Abs {
                    a: 1.0,
                    h: 1.0,
                    k: 0.0
                }
            ),
            "f(x) = |x − 1|"
        );
        assert_eq!(
            formula(
                "f",
                &Abs {
                    a: -1.0,
                    h: -2.0,
                    k: 3.0
                }
            ),
            "f(x) = −|x + 2| + 3"
        );
        assert_eq!(
            formula(
                "f",
                &Reciprocal {
                    a: 1.0,
                    h: 0.0,
                    k: 0.0
                }
            ),
            "f(x) = 1/x"
        );
        assert_eq!(
            formula(
                "f",
                &Reciprocal {
                    a: -2.0,
                    h: 1.0,
                    k: 3.0
                }
            ),
            "f(x) = −2/(x − 1) + 3"
        );
        assert_eq!(
            formula(
                "f",
                &Sin {
                    a: 1.0,
                    b: 1.0,
                    c: 0.0,
                    d: 0.0
                }
            ),
            "f(x) = sin x"
        );
        assert_eq!(
            formula(
                "f",
                &Sin {
                    a: 2.0,
                    b: 2.0,
                    c: 0.0,
                    d: 1.0
                }
            ),
            "f(x) = 2 sin 2x + 1"
        );
        assert_eq!(
            formula(
                "f",
                &Cos {
                    a: -1.0,
                    b: 1.0,
                    c: std::f64::consts::FRAC_PI_2,
                    d: 0.0
                }
            ),
            "f(x) = −cos(x − π/2)"
        );
        assert_eq!(
            formula(
                "f",
                &Exp {
                    base: 2.0,
                    a: 1.0,
                    h: 0.0,
                    k: 0.0
                }
            ),
            "f(x) = 2^{x}"
        );
        assert_eq!(
            formula(
                "f",
                &Exp {
                    base: 0.5,
                    a: 3.0,
                    h: 1.0,
                    k: -1.0
                }
            ),
            "f(x) = 3 · 0,5^{x − 1} − 1"
        );
        assert_eq!(
            formula(
                "f",
                &Log {
                    base: 2.0,
                    a: 1.0,
                    h: 0.0,
                    k: 0.0
                }
            ),
            "f(x) = log_{2} x"
        );
        assert_eq!(
            formula(
                "f",
                &Log {
                    base: 10.0,
                    a: 2.0,
                    h: -1.0,
                    k: 0.0
                }
            ),
            "f(x) = 2 lg(x + 1)"
        );
        assert_eq!(formula("", &Linear { m: 1.0, b: 0.0 }), "y = x");
    }

    #[test]
    fn domains() {
        assert_eq!(
            eval(
                &Sqrt {
                    a: 1.0,
                    h: 1.0,
                    k: 0.0
                },
                0.0
            ),
            None
        );
        assert_eq!(
            eval(
                &Log {
                    base: 2.0,
                    a: 1.0,
                    h: 0.0,
                    k: 0.0
                },
                8.0
            ),
            Some(3.0)
        );
        let iv = intervals(
            &Reciprocal {
                a: 1.0,
                h: 0.0,
                k: 0.0,
            },
            -5.0,
            5.0,
            -5.0,
            5.0,
        );
        assert_eq!(iv.len(), 2);
        assert!(iv[0].1 < 0.0 && iv[1].0 > 0.0);
        assert!(
            validate(&Log {
                base: 1.0,
                a: 1.0,
                h: 0.0,
                k: 0.0
            })
            .is_err()
        );
    }
}
