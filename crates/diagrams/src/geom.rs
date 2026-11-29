//! Tiny 2D geometry helpers (screen coordinates: x right, y down).

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct P {
    pub x: f64,
    pub y: f64,
}

pub const fn p(x: f64, y: f64) -> P {
    P { x, y }
}

impl P {
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn norm(self) -> P {
        let l = self.len();
        if l > 1e-12 {
            p(self.x / l, self.y / l)
        } else {
            p(1.0, 0.0)
        }
    }
    /// Rotated by +90° in screen coordinates.
    pub fn perp(self) -> P {
        p(-self.y, self.x)
    }
    pub fn dot(self, o: P) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: P) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn dist(self, o: P) -> f64 {
        (self - o).len()
    }
    pub fn lerp(self, o: P, t: f64) -> P {
        self + (o - self) * t
    }
    pub fn mid(self, o: P) -> P {
        self.lerp(o, 0.5)
    }
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }
    pub fn polar(angle: f64) -> P {
        p(angle.cos(), angle.sin())
    }
}

impl Add for P {
    type Output = P;
    fn add(self, o: P) -> P {
        p(self.x + o.x, self.y + o.y)
    }
}
impl Sub for P {
    type Output = P;
    fn sub(self, o: P) -> P {
        p(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for P {
    type Output = P;
    fn mul(self, k: f64) -> P {
        p(self.x * k, self.y * k)
    }
}
impl Neg for P {
    type Output = P;
    fn neg(self) -> P {
        p(-self.x, -self.y)
    }
}

/// Axis-aligned rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub fn empty() -> Rect {
        Rect {
            x0: f64::INFINITY,
            y0: f64::INFINITY,
            x1: f64::NEG_INFINITY,
            y1: f64::NEG_INFINITY,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.x0 > self.x1 || self.y0 > self.y1
    }
    pub fn include(&mut self, q: P) {
        if q.x.is_finite() && q.y.is_finite() {
            self.x0 = self.x0.min(q.x);
            self.y0 = self.y0.min(q.y);
            self.x1 = self.x1.max(q.x);
            self.y1 = self.y1.max(q.y);
        }
    }
    pub fn union(&mut self, r: &Rect) {
        if !r.is_empty() {
            self.include(p(r.x0, r.y0));
            self.include(p(r.x1, r.y1));
        }
    }
    pub fn inflate(&self, d: f64) -> Rect {
        Rect {
            x0: self.x0 - d,
            y0: self.y0 - d,
            x1: self.x1 + d,
            y1: self.y1 + d,
        }
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    pub fn contains(&self, q: P) -> bool {
        q.x >= self.x0 && q.x <= self.x1 && q.y >= self.y0 && q.y <= self.y1
    }
    pub fn within(&self, o: &Rect) -> bool {
        self.x0 >= o.x0 && self.x1 <= o.x1 && self.y0 >= o.y0 && self.y1 <= o.y1
    }
    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }
}

/// Liang–Barsky: clips segment `a`–`b` to `r`; returns the clipped endpoints.
pub fn clip_segment(a: P, b: P, r: &Rect) -> Option<(P, P)> {
    let d = b - a;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    for (pk, qk) in [
        (-d.x, a.x - r.x0),
        (d.x, r.x1 - a.x),
        (-d.y, a.y - r.y0),
        (d.y, r.y1 - a.y),
    ] {
        if pk.abs() < 1e-15 {
            if qk < 0.0 {
                return None;
            }
        } else {
            let t = qk / pk;
            if pk < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a + d * t0, a + d * t1))
}

/// Ramer–Douglas–Peucker polyline simplification.
pub fn simplify(pts: &[P], tol: f64) -> Vec<P> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let (a, b) = (pts[i], pts[j]);
        let ab = b - a;
        let l = ab.len();
        let mut best = (0.0, i);
        for (k, q) in pts.iter().enumerate().take(j).skip(i + 1) {
            let dist = if l < 1e-12 {
                q.dist(a)
            } else {
                (ab.cross(*q - a) / l).abs()
            };
            if dist > best.0 {
                best = (dist, k);
            }
        }
        if best.0 > tol {
            keep[best.1] = true;
            stack.push((i, best.1));
            stack.push((best.1, j));
        }
    }
    pts.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(q, _)| *q)
        .collect()
}

/// Foot of the perpendicular from `v` to line `u`–`w`, with the line parameter `t`.
pub fn foot(v: P, u: P, w: P) -> (P, f64) {
    let d = w - u;
    let l2 = d.dot(d).max(1e-12);
    let t = (v - u).dot(d) / l2;
    (u + d * t, t)
}
