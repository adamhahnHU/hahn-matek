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

// ---------------------------------------------------------------- figure engine v2 primitives (ADR-021 §4)

use std::fmt::Write as _;

use crate::geom::{Rect, clip_segment, p};
use crate::num::c;
use crate::svg::{INK, text_rect};

/// A segment from `from` to `to` ending in a filled arrowhead (vectors, directed edges). The line stops at the
/// arrowhead's base so the tip stays sharp.
pub fn vector_arrow(svg: &mut Svg, from: P, to: P, s: &Stroke) {
    let len = from.dist(to);
    if len < 1e-6 {
        return;
    }
    let d = (to - from).norm();
    let head = (4.0 + 3.0 * s.width).min(len * 0.45);
    svg.line(from, to - d * (head * 0.8), s);
    svg.arrow(to, d, head, head * 0.38);
}

/// Parallel marks: `count` small chevrons pointing from `a` to `b`, centred on the segment.
pub fn parallel_marks(svg: &mut Svg, a: P, b: P, count: usize) {
    let d = (b - a).norm();
    let n = d.perp() * 3.5;
    let m = a.mid(b);
    for k in 0..count {
        let tip = m + d * ((k as f64 - (count as f64 - 1.0) / 2.0) * 4.0 + 2.0);
        svg.polyline(&[tip - d * 3.5 + n, tip, tip - d * 3.5 - n], &Stroke::solid(1.0));
    }
}

/// `count` (1–3) concentric angle arcs at `v` between the rays toward `u` and `w` (equal-angle marking).
pub fn angle_arcs(svg: &mut Svg, v: P, u: P, w: P, r: f64, count: usize) {
    for k in 0..count.clamp(1, 3) {
        angle_arc(svg, v, u, w, r + 3.0 * k as f64);
    }
}

/// Unit direction of the bisector of the angle at `v` between the rays toward `u` and `w` (for angle labels).
pub fn bisector_dir(v: P, u: P, w: P) -> P {
    let b = (u - v).norm() + (w - v).norm();
    if b.len() < 1e-9 {
        (u - v).norm().perp()
    } else {
        b.norm()
    }
}

/// A curly brace along `a`–`b`, bulging toward `side` (any vector pointing away from the figure), with `label`
/// beyond its tip ("30 m" under a side). Returns the label's extent.
pub fn brace(svg: &mut Svg, a: P, b: P, side: P, label: &str, size: f64) -> Rect {
    let d = (b - a).norm();
    let mut n = d.perp();
    if n.dot(side) < 0.0 {
        n = -n;
    }
    let len = a.dist(b);
    let h = (len * 0.08).clamp(4.0, 8.0);
    let (a, b) = (a + n * 2.0, b + n * 2.0);
    let m = a.mid(b);
    let q = |t: P| format!("{},{}", c(t.x), c(t.y));
    let dpath = format!(
        "M{} Q{} {} Q{} {} M{} Q{} {} Q{} {}",
        q(a),
        q(a + n * h),
        q(a.lerp(m, 0.5) + n * h),
        q(m + n * h),
        q(m + n * (2.0 * h)),
        q(b),
        q(b + n * h),
        q(b.lerp(m, 0.5) + n * h),
        q(m + n * h),
        q(m + n * (2.0 * h)),
    );
    svg.path(&dpath, &[a, b, m + n * (2.0 * h)], &Stroke::solid(1.0), "none");
    svg.label_toward(m + n * (2.0 * h), n, 3.0, label, size)
}

/// A dimension line parallel to `a`–`b`, moved by `offset` (signed, along the left normal), with extension lines,
/// arrowheads at both ends and `label` at the middle (white knockout behind it). Returns the label's extent.
pub fn dimension_line(svg: &mut Svg, a: P, b: P, offset: f64, label: &str, size: f64) -> Rect {
    let d = (b - a).norm();
    let n = d.perp();
    let (a2, b2) = (a + n * offset, b + n * offset);
    let thin = Stroke::solid(0.7);
    let ext = n * (offset.signum() * 3.0);
    svg.line(a + n * (offset.signum() * 2.0), a2 + ext, &thin);
    svg.line(b + n * (offset.signum() * 2.0), b2 + ext, &thin);
    vector_arrow(svg, a2.mid(b2), a2, &thin);
    vector_arrow(svg, a2.mid(b2), b2, &thin);
    let center = a2.mid(b2);
    let r = text_rect(
        crate::svg::baseline_for_center(center, size),
        label,
        size,
        crate::svg::Anchor::Middle,
    );
    if !label.trim().is_empty() {
        svg.knockout(&r.inflate(1.5));
    }
    svg.text_centered(center, label, size)
}

/// The middle of the widest angular gap between `angles` (radians), or `fallback` when there are none.
pub fn widest_gap(mut angles: Vec<f64>, fallback: f64) -> f64 {
    if angles.is_empty() {
        return fallback;
    }
    for a in &mut angles {
        *a = a.rem_euclid(std::f64::consts::TAU);
    }
    angles.sort_by(f64::total_cmp);
    let mut best = (0.0, fallback);
    for (i, &a) in angles.iter().enumerate() {
        let next = if i + 1 < angles.len() {
            angles[i + 1]
        } else {
            angles[0] + std::f64::consts::TAU
        };
        let gap = next - a;
        if gap > best.0 + 1e-9 {
            best = (gap, a + gap / 2.0);
        }
    }
    best.1
}

pub use crate::spec::Fill;

impl Fill {
    /// Palette order: series 1, 2, 3, ….
    pub const PALETTE: [Fill; 6] = [
        Fill::Diagonal,
        Fill::Cross,
        Fill::Horizontal,
        Fill::Dotted,
        Fill::Solid,
        Fill::White,
    ];
}

const FILL_SPACING: f64 = 6.0;

fn hatch_lines(area: &Rect, dir: P, spacing: f64, d: &mut String) {
    // Lines perpendicular to `n` at multiples of `spacing`, clipped to the area.
    let n = dir.perp();
    let corners = [
        p(area.x0, area.y0),
        p(area.x1, area.y0),
        p(area.x0, area.y1),
        p(area.x1, area.y1),
    ];
    let proj: Vec<f64> = corners.iter().map(|q| q.dot(n)).collect();
    let lo = (proj.iter().copied().fold(f64::INFINITY, f64::min) / spacing).floor() as i64;
    let hi = (proj.iter().copied().fold(f64::NEG_INFINITY, f64::max) / spacing).ceil() as i64;
    let reach = area.w() + area.h() + 20.0;
    let mid = p((area.x0 + area.x1) / 2.0, (area.y0 + area.y1) / 2.0);
    let along = dir * mid.dot(dir);
    for k in lo..=hi {
        let base = n * (k as f64 * spacing) + along;
        if let Some((a, b)) = clip_segment(base - dir * reach, base + dir * reach, area) {
            let _ = write!(d, "M{},{} L{},{} ", c(a.x), c(a.y), c(b.x), c(b.y));
        }
    }
}

/// Fills the region with path data `region_d` (bounded by `extent`) with `fill`, using a clip path with the id
/// `{id}` (must be unique in the document; derive it from the spec like `venn.rs`). The outline is not drawn.
pub fn fill_region(svg: &mut Svg, id: &str, region_d: &str, extent: &Rect, fill: Fill) {
    match fill {
        Fill::White => return,
        Fill::Solid => {
            svg.path(region_d, &[], &Stroke::solid(0.0), INK);
            return;
        }
        _ => {}
    }
    svg.defs(&format!(
        r##"<clipPath id="{id}"><path fill="#000" stroke="none" stroke-width="0" d="{region_d}"/></clipPath>
"##
    ));
    let area = extent.inflate(1.0);
    let mut d = String::new();
    match fill {
        Fill::Diagonal => hatch_lines(&area, p(1.0, -1.0).norm(), FILL_SPACING, &mut d),
        Fill::Cross => {
            hatch_lines(&area, p(1.0, -1.0).norm(), FILL_SPACING, &mut d);
            hatch_lines(&area, p(1.0, 1.0).norm(), FILL_SPACING, &mut d);
        }
        Fill::Horizontal => hatch_lines(&area, p(1.0, 0.0), FILL_SPACING * 0.8, &mut d),
        _ => {}
    }
    svg.raw(&format!(r#"<g clip-path="url(#{id})">"#));
    svg.raw("\n");
    if fill == Fill::Dotted {
        let step = FILL_SPACING * 0.9;
        let (nx, ny) = ((area.w() / step).ceil() as i64, (area.h() / step).ceil() as i64);
        for j in 0..=ny {
            for i in 0..=nx {
                let shift = if j % 2 == 0 { 0.0 } else { step / 2.0 };
                svg.circle(
                    p(area.x0 + i as f64 * step + shift, area.y0 + j as f64 * step),
                    0.9,
                    &Stroke::solid(0.0),
                    INK,
                );
            }
        }
    } else {
        svg.path(d.trim_end(), &[], &Stroke::solid(0.8), "none");
    }
    svg.raw("</g>\n");
}

/// Deterministic label placement with collision avoidance: candidate positions around an anchor are scored
/// against the labels already placed, registered obstacles (strokes, dots) and an optional frame; the first
/// candidate with the lowest score wins.
#[derive(Debug, Default)]
pub struct LabelPlacer {
    taken: Vec<Rect>,
    frame: Option<Rect>,
}

impl LabelPlacer {
    pub fn new(frame: Option<Rect>) -> LabelPlacer {
        LabelPlacer {
            taken: Vec::new(),
            frame,
        }
    }

    /// Marks an area as occupied (a drawn segment's bounding box, a dot).
    pub fn block(&mut self, r: Rect) {
        self.taken.push(r);
    }

    fn overlap(a: &Rect, b: &Rect) -> f64 {
        let w = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0);
        let h = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
        w * h
    }

    /// Chooses the centre for `label` near `at`. `preferred` is the first direction tried (e.g. away from the
    /// figure's centroid); seven more directions follow clockwise, each at two distances.
    pub fn place(&mut self, at: P, preferred: P, gap: f64, label: &str, size: f64) -> P {
        match self.best(at, preferred, gap, label, size) {
            Some((_, center, r)) => {
                self.taken.push(r);
                center
            }
            None => at,
        }
    }

    /// Like [`LabelPlacer::place`], but tries several anchors (`(at, preferred)` pairs, in order of preference)
    /// and keeps the best spot over all of them (a circle's name anywhere along its outline).
    pub fn place_any(&mut self, anchors: &[(P, P)], gap: f64, label: &str, size: f64) -> P {
        let mut best: Option<(f64, P, Rect)> = None;
        for (k, (at, pref)) in anchors.iter().enumerate() {
            if let Some((score, center, r)) = self.best(*at, *pref, gap, label, size) {
                let score = score + k as f64 * 0.02;
                if best.as_ref().is_none_or(|(s, _, _)| score < *s - 1e-9) {
                    best = Some((score, center, r));
                }
            }
        }
        match best {
            Some((_, center, r)) => {
                self.taken.push(r);
                center
            }
            None => anchors.first().map_or(p(0.0, 0.0), |a| a.0),
        }
    }

    fn best(&self, at: P, preferred: P, gap: f64, label: &str, size: f64) -> Option<(f64, P, Rect)> {
        let pref = if preferred.len() < 1e-9 {
            p(1.0, -1.0)
        } else {
            preferred
        };
        let base = pref.angle();
        let mut best: Option<(f64, P, Rect)> = None;
        for ring in [1.0, 2.2] {
            for k in 0..8 {
                let dir = P::polar(base + std::f64::consts::FRAC_PI_4 * f64::from(k));
                let center = crate::svg::label_center(at, dir, gap * ring, label, size);
                let r = text_rect(
                    crate::svg::baseline_for_center(center, size),
                    label,
                    size,
                    crate::svg::Anchor::Middle,
                );
                let mut score: f64 = self.taken.iter().map(|t| Self::overlap(&r, t)).sum();
                if let Some(f) = &self.frame
                    && !r.within(f)
                {
                    score += r.w() * r.h();
                }
                // Prefer the first ring and directions close to the preferred one.
                score += f64::from(k.min(8 - k)) * 0.01 + (ring - 1.0) * 0.5;
                if best.as_ref().is_none_or(|(s, _, _)| score < *s - 1e-9) {
                    best = Some((score, center, r));
                }
            }
        }
        best
    }
}

/// One sheet showing every v2 primitive and rich label, for the snapshot suite and SVG lint (ADR-021 §4). Not a
/// diagram kind.
pub fn primitive_gallery() -> (String, f64, f64) {
    use crate::svg::{LABEL, MAIN, THIN};
    let mut svg = Svg::new();
    // Vectors and parallel marks: a parallelogram with vectors a and b.
    let (o, a, b) = (p(0.0, 120.0), p(110.0, 120.0), p(40.0, 50.0));
    vector_arrow(&mut svg, o, a, &MAIN);
    vector_arrow(&mut svg, o, b, &MAIN);
    svg.line(a, a + (b - o), &THIN);
    svg.line(b, a + (b - o), &THIN);
    parallel_marks(&mut svg, o, a, 1);
    parallel_marks(&mut svg, b, a + (b - o), 1);
    parallel_marks(&mut svg, o, b, 2);
    parallel_marks(&mut svg, a, a + (b - o), 2);
    let mut placer = LabelPlacer::new(None);
    for (s0, s1) in [(o, a), (o, b)] {
        let mut r = Rect::empty();
        r.include(s0);
        r.include(s1);
        placer.block(r.inflate(2.0));
    }
    let la = placer.place(o.mid(a), p(0.0, 1.0), 3.0, "\\vec{a}", LABEL);
    svg.text_centered(la, "\\vec{a}", LABEL);
    let lb = placer.place(o.mid(b), p(-1.0, 0.0), 3.0, "\\vec{b}", LABEL);
    svg.text_centered(lb, "\\vec{b}", LABEL);
    // Angle arcs (1–3) with bisector labels.
    for (k, v) in [p(200.0, 120.0), p(260.0, 120.0), p(320.0, 120.0)]
        .into_iter()
        .enumerate()
    {
        let (u, w) = (v + p(45.0, 0.0), v + p(20.0, -40.0));
        svg.line(v, u, &MAIN);
        svg.line(v, w, &MAIN);
        angle_arcs(&mut svg, v, u, w, 12.0, k + 1);
        svg.label_toward(
            v + bisector_dir(v, u, w) * 22.0,
            bisector_dir(v, u, w),
            1.0,
            "30^\\circ",
            12.0,
        );
    }
    // Brace and dimension line on a trapezoid.
    let t = [p(0.0, 240.0), p(150.0, 240.0), p(110.0, 180.0), p(40.0, 180.0)];
    svg.polygon(&t, &MAIN, "none");
    brace(&mut svg, t[0], t[1], p(0.0, 1.0), "30 m", LABEL);
    dimension_line(&mut svg, t[3], t[2], 14.0, "\\overline{CD} = 14", 12.0);
    // The six fills.
    for (k, fill) in Fill::PALETTE.into_iter().enumerate() {
        let x = 200.0 + 30.0 * k as f64;
        let r = Rect {
            x0: x,
            y0: 180.0,
            x1: x + 24.0,
            y1: 240.0,
        };
        let d = format!("M{x},180 L{},180 L{},240 L{x},240 Z", x + 24.0, x + 24.0);
        fill_region(&mut svg, &format!("hmgallery-fill{k}"), &d, &r, fill);
        svg.rect(&r, &THIN, "none");
    }
    svg.text(
        p(200.0, 262.0),
        "\\sqrt{2}  \\overrightarrow{AB}  x^2",
        LABEL,
        crate::svg::Anchor::Start,
    );
    svg.finish(6.0)
}
