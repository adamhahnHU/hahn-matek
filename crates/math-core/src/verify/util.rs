//! Shared helpers for the family verifiers: exact number parsing from JSON, rounding-aware comparison, reasons.

use num_rational::BigRational;
use num_traits::ToPrimitive;
use serde_json::{Value as Json, json};

use super::FailReason;
use crate::eval::{Env, EvalError, Value, eval_latex, parse_rational, rat_to_f64};
use crate::poly::Root;

/// A number taken from params / claimed solution, with the absolute rounding tolerance implied by how it was
/// written (`"2.33"` → ±0.005; integers, fractions and formulas → exact).
#[derive(Debug, Clone)]
pub struct Num {
    pub v: Value,
    pub tol: f64,
}

impl Num {
    pub fn exact(&self) -> Option<&BigRational> {
        self.v.exact()
    }

    pub fn f(&self) -> f64 {
        self.v.to_f64()
    }
}

pub fn reason(code: &str, en: impl Into<String>, hu: impl Into<String>) -> FailReason {
    FailReason {
        code: code.to_string(),
        detail_en: en.into(),
        detail_hu: hu.into(),
    }
}

fn decimal_tol(s: &str) -> f64 {
    let s = s.trim().replace("{,}", ".").replace(',', ".");
    if s.contains('/') {
        return 0.0;
    }
    match s.split_once('.') {
        Some((_, frac)) => {
            let d = frac.chars().take_while(char::is_ascii_digit).count();
            if d == 0 {
                0.0
            } else {
                0.5 * 10f64.powi(-(d as i32))
            }
        }
        None => 0.0,
    }
}

/// Parses a JSON number or string: integer, decimal (`2.5` / `2,5`), fraction (`7/2`), percentage (`37.5%`, only
/// when `allow_percent`), or a formula (`1+\sqrt{2}`, `36\pi`).
pub fn parse_num_ext(v: &Json, allow_percent: bool) -> Option<Num> {
    match v {
        Json::Number(n) => {
            let s = n.to_string();
            let r = parse_rational(&s)?;
            Some(Num {
                v: Value::Exact(r),
                tol: decimal_tol(&s),
            })
        }
        Json::String(s) => {
            let t = s.trim().trim_matches('$').trim();
            if allow_percent && let Some(p) = t.strip_suffix('%').or_else(|| t.strip_suffix("\\%")) {
                let inner = parse_num_ext(&Json::String(p.to_string()), false)?;
                let v = crate::eval::div_value(&inner.v, &Value::int(100)).ok()?;
                return Some(Num {
                    v,
                    tol: inner.tol / 100.0,
                });
            }
            if let Some(r) = parse_rational(t) {
                return Some(Num {
                    v: Value::Exact(r),
                    tol: decimal_tol(t),
                });
            }
            let v = eval_latex(t, &Env::new()).ok()?;
            Some(Num { v, tol: 0.0 })
        }
        _ => None,
    }
}

pub fn parse_num(v: &Json) -> Option<Num> {
    parse_num_ext(v, false)
}

/// Whether a claimed number agrees with the recomputed truth (exactly, or within its rounding).
pub fn matches(claim: &Num, truth: &Value) -> bool {
    if let (Value::Exact(c), Value::Exact(t)) = (&claim.v, truth)
        && c == t
    {
        return true;
    }
    let (c, t) = (claim.f(), truth.to_f64());
    (c - t).abs() <= claim.tol + 1e-9 * c.abs().max(t.abs()).max(1.0)
}

pub fn root_val(r: &Root) -> Value {
    crate::solve::root_value(r)
}

pub fn fmt_value(v: &Value) -> String {
    match v {
        Value::Exact(r) => {
            if r.is_integer() {
                r.to_integer().to_string()
            } else {
                let f = rat_to_f64(r);
                let dec = format!("{f}");
                if dec.len() <= 10 && parse_rational(&dec).as_ref() == Some(r) {
                    dec
                } else {
                    format!("{}/{}", r.numer(), r.denom())
                }
            }
        }
        Value::Approx(f) => {
            let s = format!("{f:.4}");
            let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
            format!("≈{s}")
        }
    }
}

/// Hungarian display: decimal comma.
pub fn fmt_hu(v: &Value) -> String {
    fmt_value(v).replace('.', ",")
}

pub fn fmt_list(vs: &[Value]) -> String {
    if vs.is_empty() {
        "none".into()
    } else {
        vs.iter().map(fmt_value).collect::<Vec<_>>().join(", ")
    }
}

pub fn fmt_list_hu(vs: &[Value]) -> String {
    if vs.is_empty() {
        "nincs".into()
    } else {
        vs.iter().map(fmt_hu).collect::<Vec<_>>().join("; ")
    }
}

/// Field access producing `invalid_params` / `invalid_solution` reasons.
pub struct Fields<'a> {
    pub obj: &'a Json,
    pub what: &'static str,
}

impl<'a> Fields<'a> {
    pub fn params(obj: &'a Json) -> Self {
        Self { obj, what: "params" }
    }

    pub fn solution(obj: &'a Json) -> Self {
        Self {
            obj,
            what: "claimed_solution",
        }
    }

    pub fn missing(&self, field: &str, expected: &str) -> FailReason {
        let code = if self.what == "params" {
            "invalid_params"
        } else {
            "invalid_solution"
        };
        let hu = if self.what == "params" {
            "A feladat adatai hiányosak vagy hibásak, ezért nem ellenőrizhető."
        } else {
            "A megadott megoldás hiányos vagy hibás formájú."
        };
        reason(
            code,
            format!("{}.{field} is missing or invalid: expected {expected}", self.what),
            hu,
        )
    }

    pub fn get(&self, field: &str) -> Option<&'a Json> {
        self.obj.get(field).filter(|v| !v.is_null())
    }

    pub fn num(&self, field: &str) -> Result<Num, FailReason> {
        self.get(field)
            .and_then(parse_num)
            .ok_or_else(|| self.missing(field, "a number"))
    }

    pub fn opt_num(&self, field: &str) -> Result<Option<Num>, FailReason> {
        match self.get(field) {
            None => Ok(None),
            Some(v) => parse_num(v)
                .map(Some)
                .ok_or_else(|| self.missing(field, "a number or null")),
        }
    }

    pub fn exact(&self, field: &str) -> Result<BigRational, FailReason> {
        self.num(field)?
            .exact()
            .cloned()
            .ok_or_else(|| self.missing(field, "an exact rational number (integer, decimal or fraction)"))
    }

    pub fn int(&self, field: &str) -> Result<i64, FailReason> {
        let r = self.exact(field)?;
        if !r.is_integer() {
            return Err(self.missing(field, "an integer"));
        }
        r.to_integer()
            .to_i64()
            .ok_or_else(|| self.missing(field, "an integer of reasonable size"))
    }

    pub fn str(&self, field: &str) -> Result<&'a str, FailReason> {
        self.get(field)
            .and_then(Json::as_str)
            .ok_or_else(|| self.missing(field, "a string"))
    }

    pub fn list(&self, field: &str) -> Result<&'a Vec<Json>, FailReason> {
        self.get(field)
            .and_then(Json::as_array)
            .ok_or_else(|| self.missing(field, "a list"))
    }

    pub fn num_list(&self, field: &str) -> Result<Vec<Num>, FailReason> {
        self.list(field)?
            .iter()
            .map(|v| parse_num(v).ok_or_else(|| self.missing(field, "a list of numbers")))
            .collect()
    }
}

/// Domain error → reason.
pub fn domain_reason(e: &EvalError, at: &str) -> FailReason {
    match e {
        EvalError::DivisionByZero => reason(
            "zero_denominator",
            format!("a denominator becomes zero at {at}"),
            format!("A(z) {at} értéknél egy nevező nulla lenne, így ez nem lehet megoldás."),
        ),
        EvalError::NegativeRadicand => reason(
            "sqrt_domain",
            format!("a square root of a negative number occurs at {at}"),
            format!("A(z) {at} értéknél negatív szám kerülne a négyzetgyökjel alá."),
        ),
        EvalError::LogDomain => reason(
            "log_domain",
            format!("a logarithm argument is not positive at {at}"),
            format!("A(z) {at} értéknél a logaritmus argumentuma nem pozitív."),
        ),
        EvalError::LogBase => reason(
            "log_base",
            format!("a logarithm base is not positive or equals 1 at {at}"),
            format!("A(z) {at} értéknél a logaritmus alapja nem pozitív vagy 1."),
        ),
        EvalError::TrigUndefined => reason(
            "trig_undefined",
            format!("tangent/cotangent is undefined at {at}"),
            format!("A(z) {at} értéknél a tangens vagy kotangens nincs értelmezve."),
        ),
        other => reason(
            "evaluation_error",
            format!("the expression cannot be evaluated at {at}: {other}"),
            format!("A kifejezés a(z) {at} értéknél nem számolható ki."),
        ),
    }
}

pub fn num_schema(desc: &str) -> Json {
    json!({"type": "string", "description": desc})
}

pub fn nullable_num_schema(desc: &str) -> Json {
    json!({"type": ["string", "null"], "description": desc})
}

pub fn obj_schema(props: Json, required: &[&str]) -> Json {
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}
