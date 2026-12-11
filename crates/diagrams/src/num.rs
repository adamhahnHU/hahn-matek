//! Number formatting: Hungarian human-readable numbers and fixed-precision SVG coordinates.

/// Trims trailing zeros (and a dangling decimal point) from a `format!("{:.N}")` result.
fn trim_zeros(mut s: String) -> String {
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_owned() } else { s }
}

/// Hungarian number with at most `dec` decimals: decimal comma, true minus sign (`−`), trimmed zeros.
pub fn hu_dec(v: f64, dec: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() {
            "?".to_owned()
        } else if v > 0.0 {
            "∞".to_owned()
        } else {
            "−∞".to_owned()
        };
    }
    trim_zeros(format!("{v:.dec$}"))
        .replace('-', "\u{2212}")
        .replace('.', ",")
}

/// Hungarian number with at most 3 decimals (`2,5`, `−3`, `0,125`).
pub fn hu(v: f64) -> String {
    hu_dec(v, 3)
}

/// SVG coordinate: at most 2 decimals, `.` separator, no `-0` (deterministic snapshots).
pub fn c(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    trim_zeros(format!("{v:.2}"))
}

/// `true` when `v` displays as zero at 3 decimals.
pub fn is_zero(v: f64) -> bool {
    hu(v) == "0"
}

/// `true` when `v` displays as one at 3 decimals.
pub fn is_one(v: f64) -> bool {
    hu(v) == "1"
}

/// A positive value as a "nice" multiple of π (`π`, `π/2`, `2π/3`) when it is one and is not a short decimal.
pub fn pi_form(v: f64) -> Option<String> {
    if v.is_nan() || v <= 0.0 || ((v * 1000.0).round() - v * 1000.0).abs() < 1e-9 {
        return None;
    }
    let q = v / std::f64::consts::PI;
    for den in [1.0_f64, 2.0, 3.0, 4.0, 6.0, 12.0] {
        let num = q * den;
        if (num - num.round()).abs() < 1e-6 && num.round() >= 1.0 {
            let n = num.round();
            let top = if n == 1.0 {
                "π".to_owned()
            } else {
                format!("{}π", hu(n))
            };
            return Some(if den == 1.0 {
                top
            } else {
                format!("{top}/{}", hu(den))
            });
        }
    }
    None
}

/// Positive magnitude for labels, preferring a π form when it is exact.
pub fn hu_or_pi(v: f64) -> String {
    pi_form(v).unwrap_or_else(|| hu(v))
}

/// FNV-1a hash, for deterministic SVG ids (clip paths) derived from a spec.
pub fn fnv(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hungarian_numbers() {
        assert_eq!(hu(2.5), "2,5");
        assert_eq!(hu(-3.0), "−3");
        assert_eq!(hu(0.125), "0,125");
        assert_eq!(hu(-0.0001), "0");
        assert_eq!(hu(10.0), "10");
        assert_eq!(c(1.005_f64 * 2.0), "2.01");
        assert_eq!(c(-0.001), "0");
        assert_eq!(pi_form(std::f64::consts::FRAC_PI_2).as_deref(), Some("π/2"));
        assert_eq!(pi_form(2.0 * std::f64::consts::PI / 3.0).as_deref(), Some("2π/3"));
        assert_eq!(pi_form(1.0), None);
    }
}
