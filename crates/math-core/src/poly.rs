//! Univariate polynomials and rational functions over [`BigRational`] (exact), with real-root finding:
//! exact rational roots (rational root theorem), closed-form quadratics and Sturm-sequence isolation otherwise.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::eval::{EvalError, Expr, rat_to_f64};

/// Coefficients from the constant term upwards; no trailing zeros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Poly(pub Vec<BigRational>);

/// A real root: exact rational, or an approximation of an irrational root.
#[derive(Debug, Clone, PartialEq)]
pub enum Root {
    Exact(BigRational),
    Approx(f64),
}

impl Root {
    pub fn to_f64(&self) -> f64 {
        match self {
            Root::Exact(r) => rat_to_f64(r),
            Root::Approx(f) => *f,
        }
    }
}

impl Poly {
    pub fn new(mut c: Vec<BigRational>) -> Self {
        while c.last().is_some_and(Zero::is_zero) {
            c.pop();
        }
        Poly(c)
    }

    pub fn zero() -> Self {
        Poly(Vec::new())
    }

    pub fn constant(r: BigRational) -> Self {
        Poly::new(vec![r])
    }

    pub fn x() -> Self {
        Poly(vec![BigRational::zero(), BigRational::one()])
    }

    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    /// Degree (`None` for the zero polynomial).
    pub fn degree(&self) -> Option<usize> {
        self.0.len().checked_sub(1)
    }

    pub fn lead(&self) -> BigRational {
        self.0.last().cloned().unwrap_or_else(BigRational::zero)
    }

    pub fn add(&self, o: &Poly) -> Poly {
        let n = self.0.len().max(o.0.len());
        let z = BigRational::zero();
        Poly::new(
            (0..n)
                .map(|i| self.0.get(i).unwrap_or(&z) + o.0.get(i).unwrap_or(&z))
                .collect(),
        )
    }

    pub fn neg(&self) -> Poly {
        Poly(self.0.iter().map(|c| -c).collect())
    }

    pub fn sub(&self, o: &Poly) -> Poly {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &Poly) -> Poly {
        if self.is_zero() || o.is_zero() {
            return Poly::zero();
        }
        let mut c = vec![BigRational::zero(); self.0.len() + o.0.len() - 1];
        for (i, a) in self.0.iter().enumerate() {
            for (j, b) in o.0.iter().enumerate() {
                c[i + j] += a * b;
            }
        }
        Poly::new(c)
    }

    pub fn scale(&self, k: &BigRational) -> Poly {
        Poly::new(self.0.iter().map(|c| c * k).collect())
    }

    pub fn pow(&self, n: u32) -> Poly {
        let mut acc = Poly::constant(BigRational::one());
        for _ in 0..n {
            acc = acc.mul(self);
        }
        acc
    }

    pub fn eval(&self, x: &BigRational) -> BigRational {
        self.0
            .iter()
            .rev()
            .fold(BigRational::zero(), |acc, c| acc * x + c)
    }

    pub fn eval_f64(&self, x: f64) -> f64 {
        self.0.iter().rev().fold(0.0, |acc, c| acc * x + rat_to_f64(c))
    }

    pub fn derivative(&self) -> Poly {
        Poly::new(
            self.0
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, c)| c * BigRational::from_integer(BigInt::from(i)))
                .collect(),
        )
    }

    /// Polynomial long division: `(quotient, remainder)`. Division by zero yields `(0, self)`.
    pub fn div_rem(&self, d: &Poly) -> (Poly, Poly) {
        let Some(dd) = d.degree() else {
            return (Poly::zero(), self.clone());
        };
        let mut rem = self.0.clone();
        let mut q = vec![BigRational::zero(); self.0.len().saturating_sub(dd)];
        let lead = d.lead();
        while rem.len() > dd && !rem.is_empty() {
            let k = rem.len() - 1 - dd;
            let coef = rem[rem.len() - 1].clone() / &lead;
            for (i, c) in d.0.iter().enumerate() {
                rem[k + i] -= &coef * c;
            }
            q[k] = coef;
            rem.pop();
            while rem.last().is_some_and(Zero::is_zero) {
                rem.pop();
            }
        }
        (Poly::new(q), Poly::new(rem))
    }

    pub fn monic(&self) -> Poly {
        let l = self.lead();
        if l.is_zero() {
            self.clone()
        } else {
            self.scale(&l.recip())
        }
    }

    pub fn gcd(&self, o: &Poly) -> Poly {
        let (mut a, mut b) = (self.clone(), o.clone());
        while !b.is_zero() {
            let (_, r) = a.div_rem(&b);
            a = b;
            b = r;
        }
        a.monic()
    }

    /// Square-free part `p / gcd(p, p')`.
    pub fn squarefree(&self) -> Poly {
        if self.degree().unwrap_or(0) < 1 {
            return self.clone();
        }
        let g = self.gcd(&self.derivative());
        self.div_rem(&g).0.monic()
    }

    /// Integer coefficients with gcd 1 (same roots).
    pub fn primitive_integer(&self) -> Vec<BigInt> {
        let lcm = self.0.iter().fold(BigInt::one(), |acc, c| acc.lcm(c.denom()));
        let ints: Vec<BigInt> = self
            .0
            .iter()
            .map(|c| (c * BigRational::from_integer(lcm.clone())).to_integer())
            .collect();
        let g = ints.iter().fold(BigInt::zero(), |acc, c| acc.gcd(c));
        if g.is_zero() {
            ints
        } else {
            ints.into_iter().map(|c| c / &g).collect()
        }
    }

    /// Distinct rational roots, ascending. `None` when the coefficients are too large to search.
    pub fn rational_roots(&self) -> Option<Vec<BigRational>> {
        if self.is_zero() {
            return Some(Vec::new());
        }
        let mut roots = Vec::new();
        let mut c = self.primitive_integer();
        if c.first().is_some_and(Zero::is_zero) {
            roots.push(BigRational::zero());
            while c.first().is_some_and(Zero::is_zero) {
                c.remove(0);
            }
        }
        if c.len() <= 1 {
            return Some(roots);
        }
        let a0 = c[0].abs();
        let an = c[c.len() - 1].abs();
        let limit = BigInt::from(1_000_000_000_000u64);
        if a0 > limit || an > limit {
            return None;
        }
        let ps = divisors(a0.to_u64()?);
        let qs = divisors(an.to_u64()?);
        let p = Poly::new(c.iter().map(|x| BigRational::from_integer(x.clone())).collect());
        for &pn in &ps {
            for &qn in &qs {
                for sign in [1i64, -1] {
                    let cand = BigRational::new(BigInt::from(pn) * sign, BigInt::from(qn));
                    if !roots.contains(&cand) && p.eval(&cand).is_zero() {
                        roots.push(cand);
                    }
                }
            }
        }
        roots.sort();
        Some(roots)
    }

    /// All distinct real roots: exact rationals where possible, approximations otherwise. Ascending.
    pub fn real_roots(&self) -> Vec<Root> {
        if self.degree().unwrap_or(0) == 0 {
            return Vec::new();
        }
        let sf = self.squarefree();
        let rationals = sf.rational_roots();
        let mut rest = sf.clone();
        let mut out: Vec<Root> = Vec::new();
        if let Some(rs) = &rationals {
            for r in rs {
                rest = rest.div_rem(&Poly::new(vec![-r.clone(), BigRational::one()])).0;
                out.push(Root::Exact(r.clone()));
            }
        }
        match rest.degree() {
            None | Some(0) => {}
            Some(1) => {
                let r = -rest.0[0].clone() / &rest.0[1];
                out.push(Root::Exact(r));
            }
            Some(2) => {
                let (c, b, a) = (&rest.0[0], &rest.0[1], &rest.0[2]);
                let d = b * b - BigRational::from_integer(BigInt::from(4)) * a * c;
                if !d.is_negative() {
                    let (bf, af, df) = (rat_to_f64(b), rat_to_f64(a), rat_to_f64(&d).sqrt());
                    if let Some(sq) = crate::eval::exact_root(&d, 2) {
                        let two_a = BigRational::from_integer(BigInt::from(2)) * a;
                        out.push(Root::Exact((-b - &sq) / &two_a));
                        out.push(Root::Exact((-b + sq) / two_a));
                    } else {
                        out.push(Root::Approx((-bf - df) / (2.0 * af)));
                        out.push(Root::Approx((-bf + df) / (2.0 * af)));
                    }
                }
            }
            Some(_) => out.extend(sturm_roots(&rest).into_iter().map(Root::Approx)),
        }
        out.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
        out
    }
}

fn divisors(n: u64) -> Vec<u64> {
    if n == 0 {
        return vec![1];
    }
    let mut small = Vec::new();
    let mut large = Vec::new();
    let mut i = 1u64;
    while i * i <= n {
        if n.is_multiple_of(i) {
            small.push(i);
            if i * i != n {
                large.push(n / i);
            }
        }
        i += 1;
    }
    small.extend(large.into_iter().rev());
    small
}

fn sign_changes(seq: &[Poly], x: &BigRational) -> usize {
    let signs: Vec<i8> = seq
        .iter()
        .map(|p| {
            let v = p.eval(x);
            if v.is_zero() {
                0
            } else if v.is_positive() {
                1
            } else {
                -1
            }
        })
        .filter(|s| *s != 0)
        .collect();
    signs.windows(2).filter(|w| w[0] != w[1]).count()
}

/// Approximate real roots of a square-free polynomial via Sturm sequences and bisection.
fn sturm_roots(p: &Poly) -> Vec<f64> {
    let mut seq = vec![p.clone(), p.derivative()];
    while let Some(last) = seq.last() {
        if last.is_zero() || last.degree() == Some(0) {
            break;
        }
        let prev = &seq[seq.len() - 2];
        let (_, r) = prev.div_rem(last);
        if r.is_zero() {
            break;
        }
        seq.push(r.neg());
    }
    // Cauchy bound
    let lead = p.lead().abs();
    let bound =
        p.0.iter()
            .map(|c| c.abs() / &lead)
            .fold(BigRational::zero(), |a, c| if c > a { c } else { a })
            + BigRational::one();
    let mut out = Vec::new();
    let mut stack = vec![(-bound.clone(), bound)];
    let mut guard = 0;
    while let Some((lo, hi)) = stack.pop() {
        guard += 1;
        if guard > 20_000 {
            break;
        }
        let n = sign_changes(&seq, &lo).saturating_sub(sign_changes(&seq, &hi));
        if n == 0 {
            continue;
        }
        let width = rat_to_f64(&(&hi - &lo));
        if n == 1 && width < 1e-13 {
            out.push(rat_to_f64(
                &((&lo + &hi) / BigRational::from_integer(BigInt::from(2))),
            ));
            continue;
        }
        if width < 1e-15 {
            out.push(rat_to_f64(&lo));
            continue;
        }
        let mid = (&lo + &hi) / BigRational::from_integer(BigInt::from(2));
        // limit denominator growth: snap the midpoint to a dyadic with bounded precision
        let mid = snap(&mid);
        if p.eval(&mid).is_zero() {
            out.push(rat_to_f64(&mid));
        }
        stack.push((mid.clone(), hi));
        stack.push((lo, mid));
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    out
}

fn snap(r: &BigRational) -> BigRational {
    if r.denom().bits() < 200 {
        return r.clone();
    }
    let scale = BigInt::one() << 160u32;
    let n = (r * BigRational::from_integer(scale.clone()))
        .floor()
        .to_integer();
    BigRational::new(n, scale)
}

/// A rational function `num / den` plus every denominator that occurred while building it (domain conditions).
#[derive(Debug, Clone, PartialEq)]
pub struct RatFunc {
    pub num: Poly,
    pub den: Poly,
    pub conditions: Vec<Poly>,
}

impl RatFunc {
    pub fn poly(p: Poly) -> Self {
        RatFunc {
            num: p,
            den: Poly::constant(BigRational::one()),
            conditions: Vec::new(),
        }
    }

    fn join(a: &RatFunc, b: &RatFunc) -> Vec<Poly> {
        let mut c = a.conditions.clone();
        c.extend(b.conditions.iter().cloned());
        c
    }

    pub fn add(&self, o: &RatFunc) -> RatFunc {
        RatFunc {
            num: self.num.mul(&o.den).add(&o.num.mul(&self.den)),
            den: self.den.mul(&o.den),
            conditions: Self::join(self, o),
        }
        .reduced()
    }

    pub fn sub(&self, o: &RatFunc) -> RatFunc {
        self.add(&o.neg())
    }

    pub fn neg(&self) -> RatFunc {
        RatFunc {
            num: self.num.neg(),
            den: self.den.clone(),
            conditions: self.conditions.clone(),
        }
    }

    pub fn mul(&self, o: &RatFunc) -> RatFunc {
        RatFunc {
            num: self.num.mul(&o.num),
            den: self.den.mul(&o.den),
            conditions: Self::join(self, o),
        }
        .reduced()
    }

    pub fn div(&self, o: &RatFunc) -> Result<RatFunc, EvalError> {
        if o.num.is_zero() {
            return Err(EvalError::DivisionByZero);
        }
        let mut conditions = Self::join(self, o);
        conditions.push(o.num.clone());
        Ok(RatFunc {
            num: self.num.mul(&o.den),
            den: self.den.mul(&o.num),
            conditions,
        }
        .reduced())
    }

    /// Cancels the common factor (conditions keep the original denominators).
    pub fn reduced(mut self) -> RatFunc {
        if self.num.is_zero() {
            self.den = Poly::constant(BigRational::one());
            return self;
        }
        let g = self.num.gcd(&self.den);
        if g.degree().unwrap_or(0) > 0 {
            self.num = self.num.div_rem(&g).0;
            self.den = self.den.div_rem(&g).0;
        }
        let l = self.den.lead();
        if !l.is_zero() {
            self.num = self.num.scale(&l.recip());
            self.den = self.den.scale(&l.recip());
        }
        self
    }

    /// Whether `x` violates a domain condition (some denominator vanishes).
    pub fn excluded(&self, x: &BigRational) -> bool {
        self.conditions.iter().any(|c| c.eval(x).is_zero()) || self.den.eval(x).is_zero()
    }

    pub fn excluded_f64(&self, x: f64) -> bool {
        self.conditions.iter().any(|c| c.eval_f64(x).abs() < 1e-9) || self.den.eval_f64(x).abs() < 1e-9
    }
}

/// Converts an expression into a rational function of `var`; fails on anything non-rational (roots, logs, |…|).
pub fn to_ratfunc(e: &Expr, var: &str) -> Result<RatFunc, EvalError> {
    let unsupported = || EvalError::Unsupported("not a rational expression".into());
    Ok(match e {
        Expr::Num(r) => RatFunc::poly(Poly::constant(r.clone())),
        Expr::Var(v) if v == var => RatFunc::poly(Poly::x()),
        Expr::Var(v) => return Err(EvalError::UnknownVariable(v.clone())),
        Expr::Neg(x) => to_ratfunc(x, var)?.neg(),
        Expr::Add(a, b) => to_ratfunc(a, var)?.add(&to_ratfunc(b, var)?),
        Expr::Sub(a, b) => to_ratfunc(a, var)?.sub(&to_ratfunc(b, var)?),
        Expr::Mul(a, b) => to_ratfunc(a, var)?.mul(&to_ratfunc(b, var)?),
        Expr::Div(a, b) => to_ratfunc(a, var)?.div(&to_ratfunc(b, var)?)?,
        Expr::Percent(x) => to_ratfunc(x, var)?.mul(&RatFunc::poly(Poly::constant(crate::eval::rat(1, 100)))),
        Expr::Pow(base, exp) => {
            let Expr::Num(n) = &**exp else {
                return Err(unsupported());
            };
            if !n.is_integer() {
                return Err(unsupported());
            }
            let k = n.to_integer().to_i64().ok_or(EvalError::Overflow)?;
            if k.unsigned_abs() > 64 {
                return Err(EvalError::Overflow);
            }
            let b = to_ratfunc(base, var)?;
            let mut acc = RatFunc::poly(Poly::constant(BigRational::one()));
            for _ in 0..k.unsigned_abs() {
                acc = acc.mul(&b);
            }
            if k < 0 {
                RatFunc::poly(Poly::constant(BigRational::one())).div(&acc)?
            } else {
                acc
            }
        }
        _ => return Err(unsupported()),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::eval::{parse_expr, rat};

    fn p(c: &[i64]) -> Poly {
        Poly::new(c.iter().map(|&x| rat(x, 1)).collect())
    }

    #[test]
    fn roots() {
        // x^2 - 5x + 6
        assert_eq!(
            p(&[6, -5, 1]).real_roots(),
            vec![Root::Exact(rat(2, 1)), Root::Exact(rat(3, 1))]
        );
        // 2x^2 - x - 1 → -1/2, 1
        assert_eq!(
            p(&[-1, -1, 2]).real_roots(),
            vec![Root::Exact(rat(-1, 2)), Root::Exact(rat(1, 1))]
        );
        // x^2 - 2 → ±√2
        let r = p(&[-2, 0, 1]).real_roots();
        assert_eq!(r.len(), 2);
        assert!((r[1].to_f64() - 2f64.sqrt()).abs() < 1e-12);
        // x^3 - 2 → one irrational root
        let r = p(&[-2, 0, 0, 1]).real_roots();
        assert_eq!(r.len(), 1);
        assert!((r[0].to_f64() - 2f64.cbrt()).abs() < 1e-9);
        // (x-1)^2 (x+2) → 1, -2 distinct
        assert_eq!(p(&[2, -3, 0, 1]).real_roots().len(), 2);
        // x^2 + 1 → none
        assert!(p(&[1, 0, 1]).real_roots().is_empty());
        // x^5 - x - 1 (no rational roots, one real)
        let r = p(&[-1, -1, 0, 0, 0, 1]).real_roots();
        assert_eq!(r.len(), 1);
        assert!(p(&[-1, -1, 0, 0, 0, 1]).eval_f64(r[0].to_f64()).abs() < 1e-9);
    }

    #[test]
    fn ratfunc_domain() {
        let e = parse_expr("\\frac{x}{x-2} - \\frac{2}{x-2}").unwrap();
        let f = to_ratfunc(&e, "x").unwrap();
        assert!(f.excluded(&rat(2, 1)));
        assert_eq!(f.num, p(&[1]));
    }
}
