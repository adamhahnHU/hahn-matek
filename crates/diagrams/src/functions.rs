//! Function families: evaluation, domains and Hungarian formula labels.

use std::f64::consts::E;

use crate::num::{hu, hu_or_pi, is_one, is_zero};
use crate::{DiagramError, FunctionFamily};

pub fn validate(f: &FunctionFamily) -> Result<(), DiagramError> {
    use FunctionFamily::*;
    let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
    let ok = match *f {
        Linear { m, b } => finite(&[m, b]),
        Quadratic { a, b, c } => finite(&[a, b, c]),
        Sqrt { a, h, k } | Abs { a, h, k } | Reciprocal { a, h, k } => finite(&[a, h, k]),
        Sin { a, b, c, d } | Cos { a, b, c, d } => finite(&[a, b, c, d]),
        Exp { base, a, h, k } | Log { base, a, h, k } => {
            finite(&[base, a, h, k]) && base > 0.0 && (base - 1.0).abs() > 1e-12
        }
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
    }
}

/// Full label: `f(x) = 2x − 3` (or `y = …` without a name).
pub fn formula(name: &str, f: &FunctionFamily) -> String {
    let name = name.trim();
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
