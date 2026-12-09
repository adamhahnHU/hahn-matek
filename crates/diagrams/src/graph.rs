//! G. Gráfok (gráfelmélet): vertices, edges (loops, multiple and directed edges, weights), four layouts.
//!
//! Physical sizing like the chart kind (ADR-021 §5): laid out in px at 96 dpi for `RenderOpts::print_width_mm`
//! (default 70 mm), so labels print at ≈ 10 pt whatever the width. Degrees come from `hm_math_core::graph`
//! (a loop counts 2). The `auto` layout is a force layout with a fixed start and iteration count, so the same spec
//! always gives the same bytes.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use hm_math_core::graph as gt;

use crate::draw::LabelPlacer;
use crate::geom::{P, Rect, p};
use crate::num::c;
use crate::svg::{PAPER, Stroke, Svg, text_metrics};
use crate::{
    DiagramError, EdgeStyle, GraphBlank, GraphLayout, GraphSpec, HitKind, HitRegion, RenderOpts,
    RenderedDiagram, VertexStyle,
};

const PX_MM: f64 = 96.0 / 25.4;
const DEFAULT_WIDTH_MM: f64 = 70.0;
const MAX_VERTICES: usize = 20;
const MAX_EDGES: usize = 60;
const LABEL: f64 = 13.3;
const SMALL: f64 = 11.5;
/// Distance between the apexes of neighbouring parallel edges.
const PARALLEL_GAP: f64 = 12.0;

/// Limits and consistency: 1–20 vertices with unique, non-empty ids; at most 60 edges, each between existing
/// vertices; finite positions.
pub fn validate(spec: &GraphSpec) -> Result<(), DiagramError> {
    let n = spec.vertices.len();
    if n == 0 || n > MAX_VERTICES || spec.edges.len() > MAX_EDGES {
        return Err(DiagramError::InvalidCount);
    }
    for (i, v) in spec.vertices.iter().enumerate() {
        let id = v.id.trim();
        if id.is_empty() || spec.vertices[..i].iter().any(|u| u.id.trim() == id) {
            return Err(DiagramError::InvalidData);
        }
        if v.pos.is_some_and(|q| !q[0].is_finite() || !q[1].is_finite()) {
            return Err(DiagramError::InvalidData);
        }
    }
    if spec
        .edges
        .iter()
        .any(|e| index(spec, &e.a).is_none() || index(spec, &e.b).is_none())
    {
        return Err(DiagramError::InvalidData);
    }
    Ok(())
}

fn index(spec: &GraphSpec, id: &str) -> Option<usize> {
    let id = id.trim();
    spec.vertices.iter().position(|v| v.id.trim() == id)
}

fn name(spec: &GraphSpec, i: usize) -> &str {
    let v = &spec.vertices[i];
    if v.label.trim().is_empty() {
        v.id.trim()
    } else {
        v.label.trim()
    }
}

/// Edges as index pairs, in spec order (spec must be valid).
fn pairs(spec: &GraphSpec) -> Vec<(usize, usize)> {
    spec.edges
        .iter()
        .filter_map(|e| Some((index(spec, &e.a)?, index(spec, &e.b)?)))
        .collect()
}

// ---------------------------------------------------------------- layout (abstract units, y down)

fn circle_pos(i: usize, n: usize) -> P {
    if n <= 1 {
        return p(0.0, 0.0);
    }
    if n == 2 {
        // Side by side reads better than one above the other.
        return p(if i == 0 { -1.0 } else { 1.0 }, 0.0);
    }
    P::polar(-FRAC_PI_2 + TAU * i as f64 / n as f64)
}

fn layout(spec: &GraphSpec, edges: &[(usize, usize)]) -> Vec<P> {
    let n = spec.vertices.len();
    match spec.layout {
        GraphLayout::Circle => (0..n).map(|i| circle_pos(i, n)).collect(),
        GraphLayout::Grid => {
            let cols = (n as f64).sqrt().ceil().max(1.0) as usize;
            (0..n).map(|i| p((i % cols) as f64, (i / cols) as f64)).collect()
        }
        GraphLayout::Manual => spec
            .vertices
            .iter()
            .enumerate()
            .map(|(i, v)| v.pos.map_or_else(|| circle_pos(i, n), |q| p(q[0], -q[1])))
            .collect(),
        GraphLayout::Auto => force_layout(n, edges),
    }
}

/// Fruchterman–Reingold from the circle layout with a tiny deterministic jitter (fixed-seed LCG) that breaks
/// symmetric stalemates; fixed iteration count and cooling schedule.
fn force_layout(n: usize, edges: &[(usize, usize)]) -> Vec<P> {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 11) as f64 / (1u64 << 53) as f64) - 0.5
    };
    let mut pos: Vec<P> = (0..n)
        .map(|i| circle_pos(i, n) + p(rnd(), rnd()) * 0.05)
        .collect();
    if n < 2 {
        return pos;
    }
    let mut links: Vec<(usize, usize)> = Vec::new();
    for &(a, b) in edges {
        let e = (a.min(b), a.max(b));
        if a != b && !links.contains(&e) {
            links.push(e);
        }
    }
    let k = (4.0 / n as f64).sqrt();
    let iters = 300;
    for it in 0..iters {
        let t = 0.15 * (1.0 - it as f64 / iters as f64) + 0.002;
        let mut disp = vec![p(0.0, 0.0); n];
        for i in 0..n {
            for j in i + 1..n {
                let d = pos[i] - pos[j];
                let len = d.len().max(0.01);
                let f = d * (k * k / (len * len));
                disp[i] = disp[i] + f;
                disp[j] = disp[j] - f;
            }
        }
        for &(a, b) in &links {
            let d = pos[a] - pos[b];
            let f = d * (d.len() / k);
            disp[a] = disp[a] - f;
            disp[b] = disp[b] + f;
        }
        // Weak pull to the centre keeps disconnected parts together.
        for i in 0..n {
            disp[i] = disp[i] - pos[i] * 0.05;
            let l = disp[i].len();
            if l > 1e-12 {
                pos[i] = pos[i] + disp[i] * (l.min(t) / l);
            }
        }
    }
    pos
}

/// Positions given in millimetres (`positions_mm`): drawn at that size around their centre, shrunk only when the
/// drawing would be wider or taller than `w` px.
fn at_size(pos: &[P], w: f64) -> Vec<P> {
    let mut bb = Rect::empty();
    for q in pos {
        bb.include(*q);
    }
    let big = (bb.w().max(bb.h()) * PX_MM).max(1e-9);
    let s = PX_MM * (w / big).min(1.0);
    let cx = (bb.x0 + bb.x1) / 2.0;
    let cy = (bb.y0 + bb.y1) / 2.0;
    pos.iter().map(|q| p((q.x - cx) * s, (q.y - cy) * s)).collect()
}

/// Scales the abstract layout into a box of `w` px wide and at most `w` px high (aspect kept).
fn fit(pos: &[P], w: f64, explicit: bool) -> Vec<P> {
    let mut bb = Rect::empty();
    for q in pos {
        bb.include(*q);
    }
    let (bw, bh) = (bb.w(), bb.h());
    let s = match (bw > 1e-9, bh > 1e-9) {
        (true, true) => (w / bw).min(w / bh),
        (true, false) => w / bw,
        (false, true) => w / bh,
        (false, false) => 1.0,
    };
    // Without an explicit print width, sparse layouts (two vertices, one row) do not spread to the full default
    // width: neighbouring vertices stay at most 22 mm apart. An explicit width is always honoured.
    let mut dmin = f64::INFINITY;
    for (i, a) in pos.iter().enumerate() {
        for b in &pos[i + 1..] {
            let d = a.dist(*b);
            if d > 1e-9 {
                dmin = dmin.min(d);
            }
        }
    }
    let s = if dmin.is_finite() && !explicit {
        s.min(22.0 * PX_MM / dmin)
    } else {
        s
    };
    let cx = (bb.x0 + bb.x1) / 2.0;
    let cy = (bb.y0 + bb.y1) / 2.0;
    pos.iter().map(|q| p((q.x - cx) * s, (q.y - cy) * s)).collect()
}

// ---------------------------------------------------------------- drawing

struct Drawn {
    svg: Svg,
    regions: Vec<HitRegion>,
    alt: String,
}

fn stroke_for(style: EdgeStyle) -> Stroke {
    match style {
        EdgeStyle::Solid => Stroke::solid(0.35 * PX_MM),
        EdgeStyle::Dashed => Stroke::dash(0.35 * PX_MM, "6 4"),
        EdgeStyle::Bold => Stroke::solid(0.8 * PX_MM),
    }
}

fn qpoint(a: P, ctl: P, b: P, t: f64) -> P {
    a * ((1.0 - t) * (1.0 - t)) + ctl * (2.0 * (1.0 - t) * t) + b * (t * t)
}

fn cpoint(a: P, c1: P, c2: P, b: P, t: f64) -> P {
    let u = 1.0 - t;
    a * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + b * (t * t * t)
}

/// Small squares along a curve, so that labels avoid the strokes without blocking whole bounding boxes.
fn block_curve(placer: &mut LabelPlacer, at: impl Fn(f64) -> P, steps: usize) {
    for k in 0..=steps {
        let q = at(k as f64 / steps as f64);
        placer.block(Rect {
            x0: q.x - 2.5,
            y0: q.y - 2.5,
            x1: q.x + 2.5,
            y1: q.y + 2.5,
        });
    }
}

fn circle_path(q: P, r: f64) -> String {
    format!(
        "M{},{} m-{r},0 a{r},{r} 0 1 0 {d},0 a{r},{r} 0 1 0 -{d},0 Z",
        c(q.x),
        c(q.y),
        r = c(r),
        d = c(2.0 * r)
    )
}

/// The middle of the widest angular gap between `angles` (radians), or `fallback` when there are none.
fn widest_gap(mut angles: Vec<f64>, fallback: f64) -> f64 {
    if angles.is_empty() {
        return fallback;
    }
    for a in &mut angles {
        *a = a.rem_euclid(TAU);
    }
    angles.sort_by(f64::total_cmp);
    let mut best = (0.0, fallback);
    for (i, &a) in angles.iter().enumerate() {
        let next = if i + 1 < angles.len() {
            angles[i + 1]
        } else {
            angles[0] + TAU
        };
        let gap = next - a;
        if gap > best.0 + 1e-9 {
            best = (gap, a + gap / 2.0);
        }
    }
    best.1
}

fn draw(spec: &GraphSpec, opts: &RenderOpts) -> Result<Drawn, DiagramError> {
    validate(spec)?;
    let width_mm = opts
        .print_width_mm
        .filter(|w| w.is_finite())
        .unwrap_or(DEFAULT_WIDTH_MM)
        .clamp(30.0, 170.0);
    // Room for vertex labels on both sides.
    let w = (width_mm * PX_MM - 2.0 * 22.0).max(40.0);
    let n = spec.vertices.len();
    let edges = pairs(spec);
    let pos = if spec.layout == GraphLayout::Manual && spec.positions_mm {
        at_size(&layout(spec, &edges), w)
    } else {
        // Manual positions are deliberate (a map): they always use the full width.
        let explicit = opts.print_width_mm.is_some_and(f64::is_finite) || spec.layout == GraphLayout::Manual;
        fit(&layout(spec, &edges), w, explicit)
    };
    let deg = gt::degrees(n, &edges);
    let ring = spec.vertex_style == VertexStyle::RingLabel;
    let names: Vec<&str> = (0..n).map(|i| name(spec, i)).collect();
    let radius = if ring {
        names
            .iter()
            .map(|s| text_metrics(s, LABEL).0 / 2.0 + 4.0)
            .fold(10.0, f64::max)
    } else {
        1.0 * PX_MM
    };
    let mut centroid = p(0.0, 0.0);
    for q in &pos {
        centroid = centroid + *q * (1.0 / n as f64);
    }
    let outward = |i: usize| {
        let d = pos[i] - centroid;
        if d.len() < 1e-6 { p(0.0, -1.0) } else { d.norm() }
    };

    let mut svg = Svg::new();
    let mut placer = LabelPlacer::new(None);
    for q in &pos {
        placer.block(Rect {
            x0: q.x - radius,
            y0: q.y - radius,
            x1: q.x + radius,
            y1: q.y + radius,
        });
    }
    let draw_edges = spec.blank == GraphBlank::None;
    // Directions of the drawn edges at each vertex (towards the curve's control point).
    let mut incident: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut labels: Vec<(P, P, String)> = Vec::new();
    if draw_edges {
        // Parallel edges between the same pair fan out symmetrically.
        let mut group: Vec<((usize, usize), usize)> = Vec::new();
        for &(a, b) in &edges {
            let key = (a.min(b), a.max(b));
            match group.iter_mut().find(|(k, _)| *k == key) {
                Some((_, m)) => *m += 1,
                None => group.push((key, 1)),
            }
        }
        let mut seen: Vec<((usize, usize), usize)> = Vec::new();
        let mut loops_at: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (ei, (&(a, b), e)) in edges.iter().zip(&spec.edges).enumerate() {
            if a == b {
                loops_at[a].push(ei);
                continue;
            }
            let key = (a.min(b), a.max(b));
            let m = group.iter().find(|(k, _)| *k == key).map_or(1, |g| g.1);
            let k = match seen.iter_mut().find(|(s, _)| *s == key) {
                Some((_, j)) => {
                    *j += 1;
                    *j - 1
                }
                None => {
                    seen.push((key, 1));
                    0
                }
            };
            let (pa, pb) = (pos[a], pos[b]);
            // Normal of the canonical direction (lower index → higher), so the fan does not depend on a/b order.
            let normal = (pos[key.1] - pos[key.0]).norm().perp();
            let offset = (k as f64 - (m as f64 - 1.0) / 2.0) * PARALLEL_GAP;
            let ctl = pa.mid(pb) + normal * (2.0 * offset);
            incident[a].push((ctl - pa).angle());
            incident[b].push((ctl - pb).angle());
            let trim_a = if ring { radius } else { 0.0 };
            let trim_b = if ring || e.directed { radius + 0.5 } else { 0.0 };
            let s = pa + (ctl - pa).norm() * trim_a;
            let t = pb + (ctl - pb).norm() * trim_b;
            let st = stroke_for(e.style);
            if offset.abs() < 1e-9 {
                svg.line(s, t, &st);
                block_curve(&mut placer, |u| s.lerp(t, u), 12);
            } else {
                let d = format!(
                    "M{},{} Q{},{} {},{}",
                    c(s.x),
                    c(s.y),
                    c(ctl.x),
                    c(ctl.y),
                    c(t.x),
                    c(t.y)
                );
                let ext: Vec<P> = (0..=8).map(|j| qpoint(s, ctl, t, f64::from(j) / 8.0)).collect();
                svg.path(&d, &ext, &st, "none");
                block_curve(&mut placer, |u| qpoint(s, ctl, t, u), 12);
            }
            if e.directed {
                svg.arrow(t, t - ctl, 9.0, 3.5);
            }
            if !e.label.trim().is_empty() {
                let mid = qpoint(pa, ctl, pb, 0.5);
                let mut side = normal * if offset.abs() < 1e-9 { 1.0 } else { offset.signum() };
                if offset.abs() < 1e-9 && side.dot(mid - centroid) < 0.0 {
                    side = -side;
                }
                labels.push((mid, side, e.label.trim().to_owned()));
            }
        }
        for (v, list) in loops_at.iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            let base = widest_gap(incident[v].clone(), outward(v).angle());
            let count = list.len();
            for (j, &ei) in list.iter().enumerate() {
                let e = &spec.edges[ei];
                let th = base + (j as f64 - (count as f64 - 1.0) / 2.0) * 0.95;
                let q = pos[v];
                let reach = radius + 34.0;
                let a0 = q + P::polar(th - 0.4) * radius;
                let b0 = q + P::polar(th + 0.4) * radius;
                let c1 = q + P::polar(th - 0.55) * reach;
                let c2 = q + P::polar(th + 0.55) * reach;
                let d = format!(
                    "M{},{} C{},{} {},{} {},{}",
                    c(a0.x),
                    c(a0.y),
                    c(c1.x),
                    c(c1.y),
                    c(c2.x),
                    c(c2.y),
                    c(b0.x),
                    c(b0.y)
                );
                let ext: Vec<P> = (0..=8)
                    .map(|k| cpoint(a0, c1, c2, b0, f64::from(k) / 8.0))
                    .collect();
                svg.path(&d, &ext, &stroke_for(e.style), "none");
                block_curve(&mut placer, |u| cpoint(a0, c1, c2, b0, u), 12);
                if e.directed {
                    svg.arrow(b0, b0 - c2, 8.0, 3.2);
                }
                incident[v].push(th);
                if !e.label.trim().is_empty() {
                    labels.push((
                        cpoint(a0, c1, c2, b0, 0.5),
                        P::polar(th),
                        e.label.trim().to_owned(),
                    ));
                }
            }
        }
    }

    // Vertices on top of the edges.
    let mut regions = Vec::new();
    for (i, q) in pos.iter().enumerate() {
        if ring {
            svg.circle(*q, radius, &Stroke::solid(0.35 * PX_MM), PAPER);
            svg.text_centered(*q, names[i], LABEL);
        } else {
            svg.dot(*q, radius);
        }
        regions.push(HitRegion {
            id: format!("vertex:{}", spec.vertices[i].id.trim()),
            kind: HitKind::Point,
            path: circle_path(*q, radius.max(8.0)),
        });
    }
    // Labels: vertex names (dot style), then degrees, then edge labels, each avoiding what is already placed.
    let away = |i: usize| {
        if incident[i].is_empty() {
            outward(i)
        } else {
            P::polar(widest_gap(incident[i].clone(), outward(i).angle()))
        }
    };
    if !ring {
        for i in 0..n {
            let at = placer.place(pos[i], away(i), radius + 3.0, names[i], LABEL);
            svg.text_centered(at, names[i], LABEL);
        }
    }
    if spec.show_degrees {
        for (i, d) in deg.iter().enumerate() {
            let text = d.to_string();
            let pref = P::polar(away(i).angle() + if ring { 0.0 } else { PI / 2.0 });
            let at = placer.place(pos[i], pref, radius + 3.0, &text, SMALL);
            svg.upright(|svg| svg.text_centered(at, &text, SMALL));
        }
    }
    for (mid, side, text) in &labels {
        let at = placer.place(*mid, *side, 3.0, text, SMALL);
        svg.text_centered(at, text, SMALL);
    }

    Ok(Drawn {
        svg,
        regions,
        alt: alt(spec, &names, &deg),
    })
}

fn alt(spec: &GraphSpec, names: &[&str], deg: &[usize]) -> String {
    let list = names.join(", ");
    if spec.blank == GraphBlank::VerticesOnly {
        let mut s = format!("Gráf csúcsai élek nélkül: {list}.");
        if spec.show_degrees {
            s.push_str(&degree_list(names, deg));
        }
        return s;
    }
    let kind = if spec.edges.iter().any(|e| e.directed) {
        "Irányított gráf"
    } else {
        "Gráf"
    };
    let mut s = format!("{kind}: {} csúcs ({list}), {} él.", names.len(), spec.edges.len());
    if spec.show_degrees {
        s.push_str(&degree_list(names, deg));
    }
    s
}

fn degree_list(names: &[&str], deg: &[usize]) -> String {
    let items: Vec<String> = names.iter().zip(deg).map(|(n, d)| format!("{n}: {d}")).collect();
    format!(" Fokszámok: {}.", items.join(", "))
}

pub fn render(spec: &GraphSpec, opts: &RenderOpts) -> Result<RenderedDiagram, DiagramError> {
    let d = draw(spec, opts)?;
    let (svg, width, height) = d.svg.finish(6.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu: d.alt,
    })
}

pub fn hit_regions(spec: &GraphSpec, opts: &RenderOpts) -> Vec<HitRegion> {
    draw(spec, opts).map(|d| d.regions).unwrap_or_default()
}
