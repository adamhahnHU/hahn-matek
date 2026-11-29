//! Semantic expressions over the presentation AST and exact evaluation (ADR-007).
//!
//! Values are exact [`BigRational`]s whenever the mathematics allows it (`\sqrt{16}`, `\log_2 8`, `\sin 30^\circ`,
//! `8^{2/3}`); otherwise they degrade to `f64` approximations. Domain violations (zero denominators, negative
//! radicands, invalid logarithms, undefined tangents) are errors, never silent NaNs.

use std::collections::HashMap;

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::ast::{Delim, Kind, Node, Row};
use crate::symbols;

/// A semantic expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(BigRational),
    Var(String),
    Pi,
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    /// `index`-th root.
    Root(Box<Expr>, Box<Expr>),
    Abs(Box<Expr>),
    /// A named function: `sin`, `cos`, `tg`, `ctg`, `log` (with optional base), `ln`, `lg`, `exp` …
    Func {
        name: String,
        base: Option<Box<Expr>>,
        arg: Box<Expr>,
    },
    /// `f^2(x)` style power of a function application.
    FuncPow(Box<Expr>, Box<Expr>),
    Factorial(Box<Expr>),
    Binom(Box<Expr>, Box<Expr>),
    /// A value in degrees (`30^\circ`). Evaluates to the number of degrees; trigonometric functions treat it as degrees.
    Degrees(Box<Expr>),
    Percent(Box<Expr>),
}

/// Relation of an equation / inequality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rel {
    Eq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub lhs: Expr,
    pub rel: Rel,
    pub rhs: Expr,
}

/// Why an expression could not be built or evaluated.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EvalError {
    #[error("division by zero")]
    DivisionByZero,
    #[error("negative number under an even root")]
    NegativeRadicand,
    #[error("logarithm of a non-positive number")]
    LogDomain,
    #[error("invalid logarithm base (must be positive and not 1)")]
    LogBase,
    #[error("tangent/cotangent undefined at this angle")]
    TrigUndefined,
    #[error("arcsin/arccos argument outside [-1, 1]")]
    TrigDomain,
    #[error("unknown variable {0}")]
    UnknownVariable(String),
    #[error("unsupported construct: {0}")]
    Unsupported(String),
    #[error("number too large")]
    Overflow,
    #[error("not a real number")]
    NotReal,
}

/// An evaluated value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Exact(BigRational),
    Approx(f64),
}

impl Value {
    pub fn int(n: i64) -> Self {
        Value::Exact(BigRational::from_integer(BigInt::from(n)))
    }

    pub fn to_f64(&self) -> f64 {
        match self {
            Value::Exact(r) => rat_to_f64(r),
            Value::Approx(f) => *f,
        }
    }

    pub fn exact(&self) -> Option<&BigRational> {
        match self {
            Value::Exact(r) => Some(r),
            Value::Approx(_) => None,
        }
    }

    pub fn is_zero(&self) -> bool {
        match self {
            Value::Exact(r) => r.is_zero(),
            Value::Approx(f) => f.abs() < 1e-12,
        }
    }

    /// Exact equality for exact values; relative tolerance `1e-9` otherwise.
    pub fn approx_eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Exact(a), Value::Exact(b)) => a == b,
            _ => {
                let (a, b) = (self.to_f64(), other.to_f64());
                (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
            }
        }
    }

    /// Sign: -1, 0, 1 (approximate values within `1e-12` of zero count as zero).
    pub fn signum(&self) -> i8 {
        match self {
            Value::Exact(r) => {
                if r.is_zero() {
                    0
                } else if r.is_positive() {
                    1
                } else {
                    -1
                }
            }
            Value::Approx(f) => {
                if f.abs() < 1e-12 {
                    0
                } else if *f > 0.0 {
                    1
                } else {
                    -1
                }
            }
        }
    }

    pub fn is_integer(&self) -> bool {
        match self {
            Value::Exact(r) => r.is_integer(),
            Value::Approx(_) => false,
        }
    }
}

pub fn rat_to_f64(r: &BigRational) -> f64 {
    r.to_f64().unwrap_or_else(|| {
        // huge numerator/denominator: scale down
        let n = r.numer().to_f64().unwrap_or(f64::INFINITY);
        let d = r.denom().to_f64().unwrap_or(f64::INFINITY);
        n / d
    })
}

pub fn rat(n: i64, d: i64) -> BigRational {
    BigRational::new(BigInt::from(n), BigInt::from(d))
}

/// Parses a decimal / fraction / integer literal (`3.5`, `3,5`, `3{,}5`, `-7/2`, `1e3` not accepted) exactly.
pub fn parse_rational(s: &str) -> Option<BigRational> {
    let s = s
        .trim()
        .replace("{,}", ".")
        .replace(',', ".")
        .replace('−', "-")
        .replace(' ', "");
    if s.is_empty() {
        return None;
    }
    if let Some((a, b)) = s.split_once('/') {
        let a = parse_rational(a)?;
        let b = parse_rational(b)?;
        if b.is_zero() {
            return None;
        }
        return Some(a / b);
    }
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s.strip_prefix('+').unwrap_or(&s)),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    if !int.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = format!("{int}{frac}");
    let n: BigInt = if digits.is_empty() {
        BigInt::zero()
    } else {
        digits.parse().ok()?
    };
    let d = BigInt::from(10u32).pow(u32::try_from(frac.len()).ok()?);
    let r = BigRational::new(n, d);
    Some(if neg { -r } else { r })
}

// ---------------------------------------------------------------------------------------------------------------
// AST → Expr
// ---------------------------------------------------------------------------------------------------------------

/// Parses a formula (normalized first) into an expression.
pub fn parse_expr(latex: &str) -> Result<Expr, EvalError> {
    let row = crate::parse_normalized(latex);
    expr_from_row(&row)
}

/// Parses `lhs REL rhs` (exactly one top-level relation).
pub fn parse_relation(latex: &str) -> Result<Relation, EvalError> {
    let row = crate::parse_normalized(latex);
    let row: Row = row.into_iter().filter(|n| !n.kind.is_transparent()).collect();
    let mut found: Option<(usize, Rel)> = None;
    for (i, n) in row.iter().enumerate() {
        let rel = match &n.kind {
            Kind::Op('=') => Some(Rel::Eq),
            Kind::Op('<') => Some(Rel::Lt),
            Kind::Op('>') => Some(Rel::Gt),
            Kind::Symbol(s) => match s.as_str() {
                "le" | "leqslant" => Some(Rel::Le),
                "ge" | "geqslant" => Some(Rel::Ge),
                "neq" => Some(Rel::Neq),
                _ => None,
            },
            _ => None,
        };
        if let Some(rel) = rel {
            if found.is_some() {
                return Err(EvalError::Unsupported("more than one relation".into()));
            }
            found = Some((i, rel));
        }
    }
    let (i, rel) = found.ok_or_else(|| EvalError::Unsupported("no relation sign".into()))?;
    Ok(Relation {
        lhs: expr_from_row(&row[..i])?,
        rel,
        rhs: expr_from_row(&row[i + 1..])?,
    })
}

pub fn expr_from_row(row: &[Node]) -> Result<Expr, EvalError> {
    let nodes: Vec<&Node> = row
        .iter()
        .filter(|n| !n.kind.is_transparent() && !is_unit_node(&n.kind))
        .collect();
    let mut p = ExprParser { nodes, pos: 0 };
    let e = p.expr()?;
    if p.pos < p.nodes.len() {
        return Err(EvalError::Unsupported(format!(
            "unexpected {:?}",
            p.nodes[p.pos].kind
        )));
    }
    Ok(e)
}

fn is_unit_node(kind: &Kind) -> bool {
    match kind {
        Kind::Text { .. } => true,
        Kind::Scripts { base, .. } => matches!(base.kind, Kind::Text { .. }),
        _ => false,
    }
}

struct ExprParser<'a> {
    nodes: Vec<&'a Node>,
    pos: usize,
}

fn b(e: Expr) -> Box<Expr> {
    Box::new(e)
}

fn starts_primary(kind: &Kind) -> bool {
    kind.is_operand() || matches!(kind, Kind::Func { .. })
}

impl<'a> ExprParser<'a> {
    fn peek(&self) -> Option<&'a Kind> {
        self.nodes.get(self.pos).map(|n| &n.kind)
    }

    fn expr(&mut self) -> Result<Expr, EvalError> {
        let mut lhs = self.term()?;
        loop {
            match self.peek() {
                Some(Kind::Op('+')) => {
                    self.pos += 1;
                    lhs = Expr::Add(b(lhs), b(self.term()?));
                }
                Some(Kind::Op('-')) => {
                    self.pos += 1;
                    lhs = Expr::Sub(b(lhs), b(self.term()?));
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn term(&mut self) -> Result<Expr, EvalError> {
        let mut lhs = self.unary()?;
        loop {
            match self.peek() {
                Some(Kind::Op('*' | ':' | '/')) => {
                    let div = !matches!(self.peek(), Some(Kind::Op('*')));
                    self.pos += 1;
                    let rhs = self.unary()?;
                    lhs = if div {
                        Expr::Div(b(lhs), b(rhs))
                    } else {
                        Expr::Mul(b(lhs), b(rhs))
                    };
                }
                Some(Kind::Symbol(s)) if matches!(s.as_str(), "cdot" | "times" | "ast" | "div") => {
                    let div = s == "div";
                    self.pos += 1;
                    let rhs = self.unary()?;
                    lhs = if div {
                        Expr::Div(b(lhs), b(rhs))
                    } else {
                        Expr::Mul(b(lhs), b(rhs))
                    };
                }
                Some(k) if starts_primary(k) => {
                    let rhs = self.postfix()?;
                    lhs = Expr::Mul(b(lhs), b(rhs));
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn unary(&mut self) -> Result<Expr, EvalError> {
        match self.peek() {
            Some(Kind::Op('-')) => {
                self.pos += 1;
                Ok(Expr::Neg(b(self.unary()?)))
            }
            Some(Kind::Op('+')) => {
                self.pos += 1;
                self.unary()
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<Expr, EvalError> {
        let mut e = self.primary()?;
        loop {
            match self.peek() {
                Some(Kind::Op('!')) => {
                    self.pos += 1;
                    e = Expr::Factorial(b(e));
                }
                Some(Kind::Symbol(s)) if s == "%" => {
                    self.pos += 1;
                    e = Expr::Percent(b(e));
                }
                _ => return Ok(e),
            }
        }
    }

    /// Function argument: a parenthesized group, or a juxtaposed product of primaries (`\sin 2x`).
    fn func_arg(&mut self) -> Result<Expr, EvalError> {
        if matches!(self.peek(), Some(Kind::Fenced { .. })) {
            return self.postfix();
        }
        let mut e = match self.peek() {
            Some(Kind::Op('-')) => {
                self.pos += 1;
                Expr::Neg(b(self.postfix()?))
            }
            _ => self.postfix()?,
        };
        while let Some(k) = self.peek() {
            if k.is_operand() && !matches!(k, Kind::Fenced { .. }) {
                e = Expr::Mul(b(e), b(self.postfix()?));
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn primary(&mut self) -> Result<Expr, EvalError> {
        let node = *self
            .nodes
            .get(self.pos)
            .ok_or_else(|| EvalError::Unsupported("missing operand".into()))?;
        self.pos += 1;
        match &node.kind {
            Kind::Func { name, .. } => {
                let arg = self.func_arg()?;
                Ok(Expr::Func {
                    name: canonical_func(name),
                    base: None,
                    arg: b(arg),
                })
            }
            Kind::Scripts { base, sub, sup } if matches!(base.kind, Kind::Func { .. }) => {
                let Kind::Func { name, .. } = &base.kind else {
                    return Err(EvalError::Unsupported("internal".into()));
                };
                let name = canonical_func(name);
                let base_expr = match sub {
                    Some(s) if name == "log" => Some(b(expr_from_row(s)?)),
                    Some(_) => return Err(EvalError::Unsupported(format!("subscript on {name}"))),
                    None => None,
                };
                let arg = self.func_arg()?;
                let f = Expr::Func {
                    name,
                    base: base_expr,
                    arg: b(arg),
                };
                match sup {
                    Some(p) => Ok(Expr::FuncPow(b(f), b(expr_from_row(p)?))),
                    None => Ok(f),
                }
            }
            other => atom(other, node),
        }
    }
}

fn canonical_func(name: &str) -> String {
    match name {
        "tan" => "tg".into(),
        "cot" => "ctg".into(),
        n => n.to_string(),
    }
}

fn number_value(n: &crate::ast::NumberLit) -> Result<BigRational, EvalError> {
    let s = match &n.frac {
        Some(f) => format!("{}.{f}", n.int),
        None => n.int.clone(),
    };
    parse_rational(&s).ok_or(EvalError::NotReal)
}

fn atom(kind: &Kind, node: &Node) -> Result<Expr, EvalError> {
    match kind {
        Kind::Number(n) => Ok(Expr::Num(number_value(n)?)),
        Kind::Letter(c) => Ok(Expr::Var(c.to_string())),
        Kind::Symbol(s) if s == "pi" => Ok(Expr::Pi),
        Kind::Symbol(s) if symbols::is_greek(s) => Ok(Expr::Var(s.clone())),
        Kind::Group(row) => expr_from_row(row),
        Kind::Fenced {
            open, close, body, ..
        } => {
            if body.iter().any(|n| matches!(n.kind, Kind::Op(',' | ';'))) {
                return Err(EvalError::Unsupported("tuple".into()));
            }
            let inner = expr_from_row(body)?;
            match (open, close) {
                (Delim::Vert | Delim::LVert, _) => Ok(Expr::Abs(b(inner))),
                (Delim::LParen | Delim::LBracket | Delim::LBrace, _) => Ok(inner),
                _ => Err(EvalError::Unsupported("interval".into())),
            }
        }
        Kind::Frac { num, den, .. } => Ok(Expr::Div(b(expr_from_row(num)?), b(expr_from_row(den)?))),
        Kind::Binom { top, bottom, .. } => Ok(Expr::Binom(b(expr_from_row(top)?), b(expr_from_row(bottom)?))),
        Kind::Sqrt { index, body } => {
            let idx = match index {
                Some(ix) => expr_from_row(ix)?,
                None => Expr::Num(rat(2, 1)),
            };
            Ok(Expr::Root(b(idx), b(expr_from_row(body)?)))
        }
        Kind::Scripts { base, sub, sup } => {
            let base_expr = match (&base.kind, sub) {
                (Kind::Letter(c), Some(s)) => Expr::Var(format!("{c}_{}", crate::latex::emit(s))),
                (_, Some(_)) => return Err(EvalError::Unsupported("subscript".into())),
                (k, None) => atom(k, base)?,
            };
            match sup {
                None => Ok(base_expr),
                Some(p) if p.len() == 1 && matches!(&p[0].kind, Kind::Symbol(s) if s == "circ") => {
                    Ok(Expr::Degrees(b(base_expr)))
                }
                Some(p) if p.iter().all(|n| matches!(n.kind, Kind::Op('\''))) => {
                    Err(EvalError::Unsupported("derivative".into()))
                }
                Some(p) => Ok(Expr::Pow(b(base_expr), b(expr_from_row(p)?))),
            }
        }
        Kind::Style { body, .. } => expr_from_row(body),
        _ => Err(EvalError::Unsupported(crate::latex::emit(std::slice::from_ref(
            node,
        )))),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// evaluation
// ---------------------------------------------------------------------------------------------------------------

pub type Env = HashMap<String, Value>;

fn approx(f: f64) -> Result<Value, EvalError> {
    if f.is_finite() {
        Ok(Value::Approx(f))
    } else {
        Err(EvalError::Overflow)
    }
}

/// Exact `n`-th root of a non-negative rational, if it exists.
pub fn exact_root(r: &BigRational, n: u32) -> Option<BigRational> {
    if n == 0 {
        return None;
    }
    if r.is_negative() {
        if n % 2 == 1 {
            return exact_root(&-r, n).map(|x| -x);
        }
        return None;
    }
    let num = r.numer().nth_root(n);
    let den = r.denom().nth_root(n);
    if num.pow(n) == *r.numer() && den.pow(n) == *r.denom() {
        Some(BigRational::new(num, den))
    } else {
        None
    }
}

fn rat_pow(base: &BigRational, exp: i64) -> Result<BigRational, EvalError> {
    if exp.unsigned_abs() > 4096 {
        return Err(EvalError::Overflow);
    }
    let bits = (base.numer().bits().max(base.denom().bits())) * exp.unsigned_abs();
    if bits > 200_000 {
        return Err(EvalError::Overflow);
    }
    if exp < 0 {
        if base.is_zero() {
            return Err(EvalError::DivisionByZero);
        }
        let e = i32::try_from(-exp).map_err(|_| EvalError::Overflow)?;
        Ok(num_traits::pow::Pow::pow(base.recip(), e))
    } else {
        let e = i32::try_from(exp).map_err(|_| EvalError::Overflow)?;
        Ok(num_traits::pow::Pow::pow(base.clone(), e))
    }
}

/// `base^exp` with exact results whenever possible.
pub fn pow_value(base: &Value, exp: &Value) -> Result<Value, EvalError> {
    if let (Value::Exact(bv), Value::Exact(ev)) = (base, exp) {
        if ev.is_integer() {
            let e = ev.to_integer().to_i64().ok_or(EvalError::Overflow)?;
            return Ok(Value::Exact(rat_pow(bv, e)?));
        }
        // rational exponent p/q
        let q = ev.denom().to_u32().ok_or(EvalError::Overflow)?;
        let p = ev.numer().to_i64().ok_or(EvalError::Overflow)?;
        if bv.is_negative() && q % 2 == 0 {
            return Err(EvalError::NegativeRadicand);
        }
        if bv.is_zero() && p < 0 {
            return Err(EvalError::DivisionByZero);
        }
        if q <= 64
            && let Some(root) = exact_root(bv, q)
        {
            return Ok(Value::Exact(rat_pow(&root, p)?));
        }
    }
    let (bf, ef) = (base.to_f64(), exp.to_f64());
    if bf < 0.0 && ef.fract() != 0.0 {
        return Err(EvalError::NotReal);
    }
    if bf == 0.0 && ef < 0.0 {
        return Err(EvalError::DivisionByZero);
    }
    approx(bf.powf(ef))
}

fn root_value(index: &Value, body: &Value) -> Result<Value, EvalError> {
    let n = match index {
        Value::Exact(r) if r.is_integer() && r.is_positive() => {
            r.to_integer().to_u32().ok_or(EvalError::Overflow)?
        }
        _ => return Err(EvalError::Unsupported("root index".into())),
    };
    if body.signum() < 0 && n % 2 == 0 {
        return Err(EvalError::NegativeRadicand);
    }
    if let Value::Exact(r) = body
        && let Some(x) = exact_root(r, n)
    {
        return Ok(Value::Exact(x));
    }
    let f = body.to_f64();
    let r = if f < 0.0 {
        -(-f).powf(1.0 / f64::from(n))
    } else {
        f.powf(1.0 / f64::from(n))
    };
    approx(r)
}

/// Exact logarithm `log_b x` when it is a rational number with a small denominator.
fn exact_log(b: &BigRational, x: &BigRational) -> Option<BigRational> {
    let kf = rat_to_f64(x).ln() / rat_to_f64(b).ln();
    if !kf.is_finite() {
        return None;
    }
    for q in 1..=6i64 {
        let pf = (kf * q as f64).round();
        if ((kf * q as f64) - pf).abs() > 1e-7 || pf.abs() > 400.0 {
            continue;
        }
        let p = pf as i64;
        // b^p == x^q ?
        let lhs = rat_pow(b, p).ok()?;
        let rhs = rat_pow(x, q).ok()?;
        if lhs == rhs {
            return Some(rat(p, q));
        }
    }
    None
}

fn log_value(base: &Value, x: &Value) -> Result<Value, EvalError> {
    if base.signum() <= 0 || base.approx_eq(&Value::int(1)) {
        return Err(EvalError::LogBase);
    }
    if x.signum() <= 0 {
        return Err(EvalError::LogDomain);
    }
    if let (Value::Exact(b), Value::Exact(v)) = (base, x)
        && let Some(k) = exact_log(b, v)
    {
        return Ok(Value::Exact(k));
    }
    approx(x.to_f64().ln() / base.to_f64().ln())
}

/// Exact sine of an exact number of degrees, when rational.
fn exact_sin_deg(d: &BigRational) -> Option<BigRational> {
    if !d.is_integer() {
        return None;
    }
    let n = d.to_integer().mod_floor(&BigInt::from(360)).to_i64()?;
    Some(match n {
        0 | 180 => rat(0, 1),
        30 | 150 => rat(1, 2),
        90 => rat(1, 1),
        210 | 330 => rat(-1, 2),
        270 => rat(-1, 1),
        _ => return None,
    })
}

fn trig(name: &str, arg: &Expr, env: &Env) -> Result<Value, EvalError> {
    let (val, degrees) = match arg {
        Expr::Degrees(inner) => (eval(inner, env)?, true),
        other => (eval(other, env)?, false),
    };
    let deg_exact = if degrees { val.exact().cloned() } else { None };
    let deg = |shift: i64| deg_exact.as_ref().map(|d| d + rat(shift, 1));
    let x = if degrees {
        val.to_f64().to_radians()
    } else {
        val.to_f64()
    };
    let sin_v = || -> Value {
        match deg(0).as_ref().and_then(exact_sin_deg) {
            Some(r) => Value::Exact(r),
            None => Value::Approx(x.sin()),
        }
    };
    let cos_v = || -> Value {
        match deg(90).as_ref().and_then(exact_sin_deg) {
            Some(r) => Value::Exact(r),
            None => Value::Approx(x.cos()),
        }
    };
    let ratio = |n: Value, d: Value| -> Result<Value, EvalError> {
        // exact special values for multiples of 45°
        if let Some(dg) = &deg_exact
            && dg.is_integer()
        {
            let m = dg
                .to_integer()
                .mod_floor(&BigInt::from(180))
                .to_i64()
                .unwrap_or(-1);
            let is_tan = name == "tg";
            let t = match (m, is_tan) {
                (0, true) | (90, false) => Some(rat(0, 1)),
                (45, _) => Some(rat(1, 1)),
                (135, _) => Some(rat(-1, 1)),
                (90, true) | (0, false) => return Err(EvalError::TrigUndefined),
                _ => None,
            };
            if let Some(t) = t {
                return Ok(Value::Exact(t));
            }
        }
        if d.is_zero() || d.to_f64().abs() < 1e-12 {
            return Err(EvalError::TrigUndefined);
        }
        div_value(&n, &d)
    };
    match name {
        "sin" => Ok(sin_v()),
        "cos" => Ok(cos_v()),
        "tg" => ratio(sin_v(), cos_v()),
        "ctg" => ratio(cos_v(), sin_v()),
        _ => Err(EvalError::Unsupported(name.into())),
    }
}

pub fn add_value(a: &Value, b: &Value) -> Result<Value, EvalError> {
    match (a, b) {
        (Value::Exact(x), Value::Exact(y)) => Ok(Value::Exact(x + y)),
        _ => approx(a.to_f64() + b.to_f64()),
    }
}

pub fn sub_value(a: &Value, b: &Value) -> Result<Value, EvalError> {
    match (a, b) {
        (Value::Exact(x), Value::Exact(y)) => Ok(Value::Exact(x - y)),
        _ => approx(a.to_f64() - b.to_f64()),
    }
}

pub fn mul_value(a: &Value, b: &Value) -> Result<Value, EvalError> {
    match (a, b) {
        (Value::Exact(x), Value::Exact(y)) => Ok(Value::Exact(x * y)),
        _ => approx(a.to_f64() * b.to_f64()),
    }
}

pub fn div_value(a: &Value, b: &Value) -> Result<Value, EvalError> {
    if b.is_zero() {
        return Err(EvalError::DivisionByZero);
    }
    match (a, b) {
        (Value::Exact(x), Value::Exact(y)) => Ok(Value::Exact(x / y)),
        _ => approx(a.to_f64() / b.to_f64()),
    }
}

fn factorial(v: &Value) -> Result<Value, EvalError> {
    let Value::Exact(r) = v else {
        return Err(EvalError::NotReal);
    };
    if !r.is_integer() || r.is_negative() {
        return Err(EvalError::NotReal);
    }
    let n = r.to_integer().to_u32().ok_or(EvalError::Overflow)?;
    if n > 2000 {
        return Err(EvalError::Overflow);
    }
    let mut acc = BigInt::one();
    for k in 2..=n {
        acc *= k;
    }
    Ok(Value::Exact(BigRational::from_integer(acc)))
}

fn binom(n: &Value, k: &Value) -> Result<Value, EvalError> {
    let (Value::Exact(n), Value::Exact(k)) = (n, k) else {
        return Err(EvalError::NotReal);
    };
    if !n.is_integer() || !k.is_integer() || n.is_negative() {
        return Err(EvalError::NotReal);
    }
    let n = n.to_integer().to_u64().ok_or(EvalError::Overflow)?;
    let k = k.to_integer().to_i64().ok_or(EvalError::Overflow)?;
    if k < 0 || k as u64 > n {
        return Ok(Value::int(0));
    }
    let k = (k as u64).min(n - k as u64);
    if k > 5000 {
        return Err(EvalError::Overflow);
    }
    let mut acc = BigInt::one();
    for i in 0..k {
        acc = acc * BigInt::from(n - i) / BigInt::from(i + 1);
    }
    Ok(Value::Exact(BigRational::from_integer(acc)))
}

/// Evaluates an expression with the given variable values. `e` and `π` are constants unless bound.
pub fn eval(e: &Expr, env: &Env) -> Result<Value, EvalError> {
    match e {
        Expr::Num(r) => Ok(Value::Exact(r.clone())),
        Expr::Var(name) => match env.get(name) {
            Some(v) => Ok(v.clone()),
            None if name == "e" => Ok(Value::Approx(std::f64::consts::E)),
            None => Err(EvalError::UnknownVariable(name.clone())),
        },
        Expr::Pi => Ok(Value::Approx(std::f64::consts::PI)),
        Expr::Neg(x) => match eval(x, env)? {
            Value::Exact(r) => Ok(Value::Exact(-r)),
            Value::Approx(f) => Ok(Value::Approx(-f)),
        },
        Expr::Add(a, b) => add_value(&eval(a, env)?, &eval(b, env)?),
        Expr::Sub(a, b) => sub_value(&eval(a, env)?, &eval(b, env)?),
        Expr::Mul(a, b) => mul_value(&eval(a, env)?, &eval(b, env)?),
        Expr::Div(a, b) => {
            let num = eval(a, env)?;
            let den = eval(b, env)?;
            div_value(&num, &den)
        }
        Expr::Pow(a, b) => {
            let base = eval(a, env)?;
            let exp = eval(b, env)?;
            pow_value(&base, &exp)
        }
        Expr::Root(i, x) => root_value(&eval(i, env)?, &eval(x, env)?),
        Expr::Abs(x) => match eval(x, env)? {
            Value::Exact(r) => Ok(Value::Exact(r.abs())),
            Value::Approx(f) => Ok(Value::Approx(f.abs())),
        },
        Expr::Func { name, base, arg } => match name.as_str() {
            "sin" | "cos" | "tg" | "ctg" => trig(name, arg, env),
            "log" => {
                let b = match base {
                    Some(b) => eval(b, env)?,
                    None => Value::int(10),
                };
                log_value(&b, &eval(arg, env)?)
            }
            "lg" => log_value(&Value::int(10), &eval(arg, env)?),
            "ln" => {
                let v = eval(arg, env)?;
                if v.signum() <= 0 {
                    return Err(EvalError::LogDomain);
                }
                if v.approx_eq(&Value::int(1)) {
                    return Ok(Value::int(0));
                }
                approx(v.to_f64().ln())
            }
            "exp" => {
                let v = eval(arg, env)?;
                if v.is_zero() {
                    return Ok(Value::int(1));
                }
                approx(v.to_f64().exp())
            }
            "arcsin" | "arccos" => {
                let v = eval(arg, env)?.to_f64();
                if !(-1.0 - 1e-12..=1.0 + 1e-12).contains(&v) {
                    return Err(EvalError::TrigDomain);
                }
                let r = if name == "arcsin" {
                    v.clamp(-1.0, 1.0).asin()
                } else {
                    v.clamp(-1.0, 1.0).acos()
                };
                approx(r.to_degrees())
            }
            "arctan" | "arctg" => approx(eval(arg, env)?.to_f64().atan().to_degrees()),
            other => Err(EvalError::Unsupported(other.into())),
        },
        Expr::FuncPow(f, p) => pow_value(&eval(f, env)?, &eval(p, env)?),
        Expr::Factorial(x) => factorial(&eval(x, env)?),
        Expr::Binom(n, k) => binom(&eval(n, env)?, &eval(k, env)?),
        Expr::Degrees(x) => eval(x, env),
        Expr::Percent(x) => div_value(&eval(x, env)?, &Value::int(100)),
    }
}

/// Free variables of an expression (excluding the constant `e` when unbound is the caller's concern).
pub fn variables(e: &Expr, out: &mut Vec<String>) {
    let mut push = |s: &String| {
        if !out.contains(s) {
            out.push(s.clone());
        }
    };
    match e {
        Expr::Var(v) => push(v),
        Expr::Num(_) | Expr::Pi => {}
        Expr::Neg(x) | Expr::Abs(x) | Expr::Factorial(x) | Expr::Degrees(x) | Expr::Percent(x) => {
            variables(x, out)
        }
        Expr::Add(a, b)
        | Expr::Sub(a, b)
        | Expr::Mul(a, b)
        | Expr::Div(a, b)
        | Expr::Pow(a, b)
        | Expr::Root(a, b)
        | Expr::Binom(a, b)
        | Expr::FuncPow(a, b) => {
            variables(a, out);
            variables(b, out);
        }
        Expr::Func { base, arg, .. } => {
            if let Some(b) = base {
                variables(b, out);
            }
            variables(arg, out);
        }
    }
}

/// Convenience: evaluates a formula with one variable bound.
pub fn eval_latex(latex: &str, env: &Env) -> Result<Value, EvalError> {
    eval(&parse_expr(latex)?, env)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn ev(s: &str) -> Value {
        eval_latex(s, &Env::new()).unwrap()
    }

    fn exact(s: &str) -> BigRational {
        ev(s).exact().cloned().unwrap()
    }

    #[test]
    fn exact_arithmetic() {
        assert_eq!(exact("\\frac{1}{2} + \\frac{1}{3}"), rat(5, 6));
        assert_eq!(exact("3{,}5 \\cdot 2"), rat(7, 1));
        assert_eq!(exact("2^{10}"), rat(1024, 1));
        assert_eq!(exact("8^{\\frac{2}{3}}"), rat(4, 1));
        assert_eq!(exact("\\sqrt{16} + \\sqrt[3]{-27}"), rat(1, 1));
        assert_eq!(exact("\\log_2 8"), rat(3, 1));
        assert_eq!(exact("\\lg 1000"), rat(3, 1));
        assert_eq!(exact("\\log_4 2"), rat(1, 2));
        assert_eq!(exact("\\sin 30^\\circ"), rat(1, 2));
        assert_eq!(exact("\\operatorname{tg} 45^\\circ"), rat(1, 1));
        assert_eq!(exact("|-3| + 5!"), rat(123, 1));
        assert_eq!(exact("\\binom{5}{2}"), rat(10, 1));
        assert_eq!(exact("2(3+4)"), rat(14, 1));
        assert_eq!(exact("12 : 4"), rat(3, 1));
        assert_eq!(exact("-2^2"), rat(-4, 1));
        assert_eq!(exact("10\\%"), rat(1, 10));
        assert!((ev("\\sqrt{2}").to_f64() - 2f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn domain_errors() {
        let env = Env::from([("x".to_string(), Value::int(2))]);
        assert_eq!(eval_latex("\\frac{1}{x-2}", &env), Err(EvalError::DivisionByZero));
        assert_eq!(eval_latex("\\sqrt{x-3}", &env), Err(EvalError::NegativeRadicand));
        assert_eq!(eval_latex("\\log_2(x-2)", &env), Err(EvalError::LogDomain));
        assert_eq!(eval_latex("\\log_1 x", &env), Err(EvalError::LogBase));
        assert_eq!(
            eval_latex("\\operatorname{tg} 90^\\circ", &env),
            Err(EvalError::TrigUndefined)
        );
    }

    #[test]
    fn relations_and_parsing() {
        let r = parse_relation("x^2 - 5x + 6 = 0").unwrap();
        assert_eq!(r.rel, Rel::Eq);
        let env = Env::from([("x".to_string(), Value::int(3))]);
        assert!(eval(&r.lhs, &env).unwrap().is_zero());
        assert_eq!(parse_rational("-3,25"), Some(rat(-13, 4)));
        assert_eq!(parse_rational("7/2"), Some(rat(7, 2)));
        assert_eq!(parse_rational("abc"), None);
        assert_eq!(exact("\\frac{x}{2}".replace('x', "6").as_str()), rat(3, 1));
    }
}
