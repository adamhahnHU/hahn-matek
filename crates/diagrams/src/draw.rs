//! Shared drawing primitives used by several builders.

use std::f64::consts::PI;

use crate::geom::{P, foot};
use crate::svg::{Stroke, Svg};

/// Signed sweep (screen orientation) from direction `from` to direction `to`, in (−π, π].
pub fn sweep_between(from: P, to: P) -> f64 {
    let mut d = to.angle() - from.angle();
    while d <= -PI {
        d += 2.0 * PI;
    }
    while d > PI {
        d -= 2.0 * PI;
    }
    d
}

/// Hungarian right-angle mark: a quarter arc of radius `r` between the two rays plus a central dot.
pub fn right_angle_mark(svg: &mut Svg, at: P, d1: P, d2: P, r: f64) {
    let (d1, d2) = (d1.norm(), d2.norm());
    svg.arc(at, r, d1.angle(), sweep_between(d1, d2), &Stroke::solid(1.0));
    svg.dot(at + (d1 + d2).norm() * (r * 0.45), 1.5);
}

/// Angle arc at `v` between rays toward `u` and `w`.
pub fn angle_arc(svg: &mut Svg, v: P, u: P, w: P, r: f64) {
    let (du, dw) = ((u - v).norm(), (w - v).norm());
    svg.arc(v, r, du.angle(), sweep_between(du, dw), &Stroke::solid(1.0));
}

/// Perpendicular (dashed) from `v` to line `u`–`w`, with the side extended (dashed) when the foot falls outside, a
/// right-angle mark at the foot, and an optional label next to the segment. Returns the foot point.
pub fn altitude(svg: &mut Svg, v: P, u: P, w: P, label: &str, size: f64) -> P {
    let (f, t) = foot(v, u, w);
    if t < 0.0 {
        svg.line(u, f, &Stroke::dash(0.9, "3 3"));
    } else if t > 1.0 {
        svg.line(w, f, &Stroke::dash(0.9, "3 3"));
    }
    if v.dist(f) < 1.0 {
        return f;
    }
    svg.line(v, f, &Stroke::dashed(1.2));
    // Ray along the side toward the segment interior (toward the longer part).
    let along = if t < 0.5 { w - f } else { u - f };
    let along = if along.len() < 1e-9 { w - u } else { along };
    let r = (v.dist(f) * 0.25).clamp(6.0, 10.0);
    right_angle_mark(svg, f, v - f, along, r);
    if !label.is_empty() {
        let dir = (v - f).norm().perp();
        let dir = if dir.dot(along) > 0.0 { -dir } else { dir };
        svg.label_toward(v.mid(f), dir, 3.0, label, size);
    }
    f
}

/// Small perpendicular tick marks (equal-length marks) at the middle of segment `a`–`b`.
pub fn equal_ticks(svg: &mut Svg, a: P, b: P, count: usize) {
    let d = (b - a).norm();
    let n = d.perp() * 4.0;
    let m = a.mid(b);
    for k in 0..count {
        let off = d * ((k as f64 - (count as f64 - 1.0) / 2.0) * 3.0);
        svg.line(m + off - n, m + off + n, &Stroke::solid(1.0));
    }
}
