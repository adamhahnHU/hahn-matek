//! A. Koordináta-rendszer és függvényábrázolás.

use crate::draw::{Fill, fill_region, vector_arrow};
use crate::functions::{domain_bounds, eval, formula, in_domain, intervals, validate, validate_domain};
use crate::geom::{P, Rect, clip_segment, p, simplify};
use crate::num::{c, fnv, hu};
use crate::svg::{Anchor, GRID, LABEL, SMALL, Stroke, Svg, plain, text_metrics, text_rect};
use crate::{
    CoordinateSpec, DiagramError, Domain, Endpoint, FunctionFamily, FunctionPlot, LineStyle, RenderedDiagram,
};

const MAX_SPAN: f64 = 2000.0;
const MAX_FUNCTIONS: usize = 6;
const MAX_OBJECTS: usize = 12;
const MAX_POLYGON: usize = 20;
/// Most ticks per axis with a teacher-given step.
const MAX_STEP_TICKS: f64 = 200.0;
const ARROW_EXT: f64 = 14.0;

struct Plot {
    x_min: f64,
    y_max: f64,
    ux: f64,
    uy: f64,
    w: f64,
    h: f64,
}

impl Plot {
    fn s(&self, x: f64, y: f64) -> P {
        p((x - self.x_min) * self.ux, (self.y_max - y) * self.uy)
    }
    fn wx(&self, sx: f64) -> f64 {
        self.x_min + sx / self.ux
    }
    fn rect(&self) -> Rect {
        Rect {
            x0: 0.0,
            y0: 0.0,
            x1: self.w,
            y1: self.h,
        }
    }
}

/// Obstacles for label placement.
#[derive(Default)]
struct Obstacles {
    segs: Vec<(P, P)>,
    rects: Vec<Rect>,
}

impl Obstacles {
    fn score(&self, r: &Rect, bounds: &Rect) -> f64 {
        let inflated = r.inflate(2.0);
        let mut s = 0.0;
        for (a, b) in &self.segs {
            if clip_segment(*a, *b, &inflated).is_some() {
                s += 10.0;
            }
        }
        for o in &self.rects {
            if o.intersects(&inflated) {
                s += 100.0;
            }
        }
        if !r.within(&bounds.inflate(4.0)) {
            s += 30.0;
        }
        s
    }
    fn add_polyline(&mut self, pts: &[P]) {
        for w in pts.windows(2) {
            self.segs.push((w[0], w[1]));
        }
    }
}

fn validate_spec(spec: &CoordinateSpec) -> Result<(), DiagramError> {
    let vals = [spec.x_min, spec.x_max, spec.y_min, spec.y_max];
    if vals.iter().any(|v| !v.is_finite())
        || spec.x_max <= spec.x_min
        || spec.y_max <= spec.y_min
        || spec.x_max - spec.x_min > MAX_SPAN
        || spec.y_max - spec.y_min > MAX_SPAN
    {
        return Err(DiagramError::InvalidRange);
    }
    if spec.functions.len() > MAX_FUNCTIONS {
        return Err(DiagramError::InvalidCount);
    }
    for f in &spec.functions {
        validate(&f.family)?;
        if let Some(d) = &f.domain {
            validate_domain(d)?;
        }
    }
    if spec.points.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
        return Err(DiagramError::InvalidDimension);
    }
    for (step, span) in [
        (spec.x_step, spec.x_max - spec.x_min),
        (spec.y_step, spec.y_max - spec.y_min),
    ] {
        if let Some(k) = step
            && (!k.is_finite() || k <= 0.0 || span / k > MAX_STEP_TICKS)
        {
            return Err(DiagramError::InvalidRange);
        }
    }
    let counts = [
        spec.lines.len(),
        spec.segments.len(),
        spec.polygons.len(),
        spec.circles.len(),
        spec.vectors.len(),
    ];
    if counts.iter().any(|n| *n > MAX_OBJECTS)
        || spec
            .polygons
            .iter()
            .any(|g| g.points.len() < 3 || g.points.len() > MAX_POLYGON)
    {
        return Err(DiagramError::InvalidCount);
    }
    let fin = |v: &[f64]| v.iter().all(|x| x.is_finite());
    let ok = spec
        .lines
        .iter()
        .all(|l| fin(&[l.a, l.b, l.c]) && (l.a != 0.0 || l.b != 0.0))
        && spec.segments.iter().all(|g| fin(&g.from) && fin(&g.to))
        && spec.polygons.iter().all(|g| g.points.iter().all(|q| fin(q)))
        && spec
            .circles
            .iter()
            .all(|k| fin(&k.center) && k.r.is_finite() && k.r > 0.0)
        && spec
            .vectors
            .iter()
            .all(|v| fin(&v.to) && v.from.is_none_or(|f| fin(&f)));
    if !ok {
        return Err(DiagramError::InvalidDimension);
    }
    Ok(())
}

/// One drawable part of a function plot: a family on `[lo, hi]`, and the domain whose ends get dots. A plain
/// function is one part; a piecewise one has a part per piece.
struct Part<'a> {
    family: &'a FunctionFamily,
    lo: f64,
    hi: f64,
    domain: Option<Domain>,
}

impl Part<'_> {
    fn allows(&self, x: f64) -> bool {
        self.domain.is_none_or(|d| in_domain(&d, x))
    }
}

/// The tighter of two domains at each end.
fn narrow(inner: Domain, outer: Option<Domain>) -> Domain {
    let Some(o) = outer else { return inner };
    // The intersection of the two domains: the tighter end wins; at equal ends an open end wins.
    let pick = |a: Endpoint, b: Endpoint, b_tighter: bool| {
        if a.value == b.value {
            Endpoint {
                value: a.value,
                closed: a.closed && b.closed,
            }
        } else if b_tighter {
            b
        } else {
            a
        }
    };
    let from = match (inner.from, o.from) {
        (Some(a), Some(b)) => Some(pick(a, b, b.value > a.value)),
        (a, b) => a.or(b),
    };
    let to = match (inner.to, o.to) {
        (Some(a), Some(b)) => Some(pick(a, b, b.value < a.value)),
        (a, b) => a.or(b),
    };
    Domain { from, to }
}

fn parts(fp: &FunctionPlot) -> Vec<Part<'_>> {
    let (dlo, dhi) = fp
        .domain
        .as_ref()
        .map_or((f64::NEG_INFINITY, f64::INFINITY), domain_bounds);
    match &fp.family {
        FunctionFamily::Piecewise { pieces } => pieces
            .iter()
            .filter_map(|pc| {
                let (lo, hi) = domain_bounds(&pc.domain);
                let (lo, hi) = (lo.max(dlo), hi.min(dhi));
                (hi > lo).then(|| Part {
                    family: &pc.family,
                    lo,
                    hi,
                    domain: Some(narrow(pc.domain, fp.domain)),
                })
            })
            .collect(),
        f => vec![Part {
            family: f,
            lo: dlo,
            hi: dhi,
            domain: fp.domain,
        }],
    }
}

fn line_stroke(style: LineStyle, width: f64) -> Stroke {
    match style {
        LineStyle::Solid => Stroke::solid(width),
        LineStyle::Dashed => Stroke::dash(width, "7 4"),
        LineStyle::Dotted => Stroke::dash(width, "0.5 3.5"),
        LineStyle::DashDot => Stroke::dash(width, "8 3 1 3"),
    }
}

/// Equal units on both axes unless the aspect ratio is extreme.
fn units(xs: f64, ys: f64) -> (f64, f64) {
    let ux = (460.0 / xs).min(60.0);
    let uy = (400.0 / ys).min(60.0);
    let ratio = ux.max(uy) / ux.min(uy);
    if ratio <= 2.5 {
        let u = ux.min(uy);
        (u, u)
    } else {
        (ux, uy)
    }
}

const STEPS: [f64; 12] = [
    1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0,
];

/// (tick step, label step) in world units.
fn steps(u: f64, label_px: f64) -> (f64, f64) {
    let tick = STEPS.iter().copied().find(|k| k * u >= 8.0).unwrap_or(5000.0);
    let label = STEPS
        .iter()
        .copied()
        .find(|k| *k >= tick && (k / tick).fract() == 0.0 && k * u >= label_px)
        .unwrap_or(5000.0);
    (tick, label)
}

/// (tick step, label step) for a teacher-given step: ticks at every step, labels at the smallest multiple that fits.
fn custom_steps(step: f64, u: f64, label_px: f64) -> (f64, f64) {
    let label = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0]
        .iter()
        .map(|k| k * step)
        .find(|k| k * u >= label_px)
        .unwrap_or(step * 200.0);
    (step, label)
}

fn multiples(lo: f64, hi: f64, k: f64) -> Vec<f64> {
    let i0 = (lo / k - 1e-9).ceil() as i64;
    let i1 = (hi / k + 1e-9).floor() as i64;
    (i0..=i1).map(|i| i as f64 * k).collect()
}

fn eval_screen(f: &FunctionFamily, plot: &Plot, x: f64) -> Option<P> {
    let y = eval(f, x)?;
    let q = plot.s(x, y);
    Some(p(q.x, q.y.clamp(-1e5, 1e5)))
}

fn refine(f: &FunctionFamily, plot: &Plot, a: (f64, P), b: (f64, P), depth: u32, out: &mut Vec<P>) {
    let (x0, p0) = a;
    let (x1, p1) = b;
    let same_side = (p0.y < 0.0 && p1.y < 0.0) || (p0.y > plot.h && p1.y > plot.h);
    if depth < 14 && !same_side {
        let xm = (x0 + x1) / 2.0;
        if let Some(pm) = eval_screen(f, plot, xm) {
            let dev = pm.dist(p0.mid(p1));
            if p0.dist(p1) > 3.0 || dev > 0.2 {
                refine(f, plot, a, (xm, pm), depth + 1, out);
                refine(f, plot, (xm, pm), b, depth + 1, out);
                return;
            }
        }
    }
    out.push(p1);
}

/// Unclipped screen-space runs of a function on `[lo, hi]` (one run per domain interval).
fn trace(f: &FunctionFamily, plot: &Plot, y_min: f64, lo: f64, hi: f64) -> Vec<Vec<P>> {
    let x_max = plot.wx(plot.w);
    let y_max = plot.y_max;
    let mut runs = Vec::new();
    for (a, b) in intervals(f, plot.x_min.max(lo), x_max.min(hi), y_min, y_max) {
        let n = 160;
        let mut run: Vec<P> = Vec::new();
        let mut prev: Option<(f64, P)> = None;
        for i in 0..=n {
            let x = a + (b - a) * f64::from(i) / f64::from(n);
            match eval_screen(f, plot, x) {
                Some(q) => {
                    match prev {
                        Some(pv) => refine(f, plot, pv, (x, q), 0, &mut run),
                        None => run.push(q),
                    }
                    prev = Some((x, q));
                }
                None => {
                    if run.len() >= 2 {
                        runs.push(std::mem::take(&mut run));
                    }
                    run.clear();
                    prev = None;
                }
            }
        }
        if run.len() >= 2 {
            runs.push(run);
        }
    }
    runs
}

/// Clips runs to the plot box and simplifies them.
fn clip_runs(runs: &[Vec<P>], r: &Rect) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    for run in runs {
        let mut cur: Vec<P> = Vec::new();
        for w in run.windows(2) {
            match clip_segment(w[0], w[1], r) {
                Some((ca, cb)) => {
                    if let Some(last) = cur.last() {
                        if last.dist(ca) > 1e-6 {
                            out.push(std::mem::take(&mut cur));
                            cur.push(ca);
                        }
                    } else {
                        cur.push(ca);
                    }
                    cur.push(cb);
                    if cb.dist(w[1]) > 1e-6 {
                        out.push(std::mem::take(&mut cur));
                    }
                }
                None => {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                }
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out.into_iter()
        .filter(|r| r.len() >= 2)
        .map(|r| simplify(&r, 0.15))
        .collect()
}

// ------------------------------------------------------------------ key points

fn bisect(g: &dyn Fn(f64) -> Option<f64>, mut a: f64, mut b: f64) -> Option<f64> {
    let mut ga = g(a)?;
    for _ in 0..80 {
        let m = (a + b) / 2.0;
        let gm = g(m)?;
        if gm == 0.0 {
            return Some(m);
        }
        if (ga < 0.0) == (gm < 0.0) {
            a = m;
            ga = gm;
        } else {
            b = m;
        }
    }
    Some((a + b) / 2.0)
}

/// Zeros of `g` on `[a, b]`: sign changes plus tangential zeros (local minima of |g| that reach 0).
fn zeros(g: &dyn Fn(f64) -> Option<f64>, a: f64, b: f64, tol: f64) -> Vec<f64> {
    let n = 1500;
    let xs: Vec<f64> = (0..=n)
        .map(|i| a + (b - a) * f64::from(i) / f64::from(n))
        .collect();
    let vs: Vec<Option<f64>> = xs.iter().map(|&x| g(x)).collect();
    // Identically zero (e.g. the same function twice) → no isolated points.
    if vs.iter().all(|v| v.is_some_and(|v| v.abs() < tol)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..n as usize {
        let (Some(v0), Some(v1)) = (vs[i], vs[i + 1]) else {
            continue;
        };
        if v0 == 0.0 {
            out.push(xs[i]);
        } else if (v0 < 0.0) != (v1 < 0.0)
            && v1 != 0.0
            && let Some(r) = bisect(g, xs[i], xs[i + 1])
            && g(r).is_some_and(|v| v.abs() < tol.max(1e-6))
        {
            out.push(r);
        }
        if i > 0
            && let Some(vp) = vs[i - 1]
            && v0.abs() < vp.abs()
            && v0.abs() <= v1.abs()
            && (vp < 0.0) == (v0 < 0.0)
            && (v1 < 0.0) == (v0 < 0.0)
            && v0 != 0.0
        {
            // Golden-section minimum of |g| on [x_{i-1}, x_{i+1}].
            let (mut lo, mut hi) = (xs[i - 1], xs[i + 1]);
            let phi = 0.618_033_988_75;
            for _ in 0..80 {
                let m1 = hi - (hi - lo) * phi;
                let m2 = lo + (hi - lo) * phi;
                let f1 = g(m1).map_or(f64::INFINITY, f64::abs);
                let f2 = g(m2).map_or(f64::INFINITY, f64::abs);
                if f1 < f2 {
                    hi = m2;
                } else {
                    lo = m1;
                }
            }
            let m = (lo + hi) / 2.0;
            if g(m).is_some_and(|v| v.abs() < tol) {
                out.push(m);
            }
        }
    }
    if let Some(Some(v)) = vs.last()
        && *v == 0.0
    {
        out.push(b);
    }
    out
}

fn intersect_intervals(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(a0, a1) in a {
        for &(b0, b1) in b {
            let (lo, hi) = (a0.max(b0), a1.min(b1));
            if hi > lo {
                out.push((lo, hi));
            }
        }
    }
    out
}

fn key_points(spec: &CoordinateSpec) -> Vec<(f64, f64)> {
    let (x0, x1, y0, y1) = (spec.x_min, spec.x_max, spec.y_min, spec.y_max);
    let tol = 1e-7 * (1.0 + (y1 - y0));
    let mut pts = Vec::new();
    let all: Vec<Vec<Part>> = spec.functions.iter().map(parts).collect();
    for part in all.iter().flatten() {
        let f = part.family;
        let g = |x: f64| eval(f, x);
        for (a, b) in intervals(f, x0.max(part.lo), x1.min(part.hi), y0, y1) {
            for r in zeros(&g, a, b, tol) {
                if part.allows(r) {
                    pts.push((r, 0.0));
                }
            }
        }
        match *f {
            FunctionFamily::Quadratic { a, b, c } if a != 0.0 => {
                let xv = -b / (2.0 * a);
                if part.allows(xv) {
                    pts.push((xv, (a * xv + b) * xv + c));
                }
            }
            FunctionFamily::Abs { a, h, k } if a != 0.0 && part.allows(h) => pts.push((h, k)),
            _ => {}
        }
    }
    for i in 0..all.len() {
        for j in i + 1..all.len() {
            for (pf, pg) in all[i].iter().flat_map(|a| all[j].iter().map(move |b| (a, b))) {
                let (f, g) = (pf.family, pg.family);
                let diff = |x: f64| Some(eval(f, x)? - eval(g, x)?);
                let common = intersect_intervals(
                    &intervals(f, x0.max(pf.lo), x1.min(pf.hi), y0, y1),
                    &intervals(g, x0.max(pg.lo), x1.min(pg.hi), y0, y1),
                );
                for (a, b) in common {
                    for r in zeros(&diff, a, b, tol) {
                        if let Some(y) = eval(f, r)
                            && pf.allows(r)
                            && pg.allows(r)
                        {
                            pts.push((r, y));
                        }
                    }
                }
            }
        }
    }
    pts.retain(|&(x, y)| {
        x >= x0 - 1e-9 && x <= x1 + 1e-9 && y >= y0 - 1e-9 && y <= y1 + 1e-9 && x.is_finite() && y.is_finite()
    });
    pts
}

// ------------------------------------------------------------------ render

/// Visible points along the clipped curve at the given arc-length fractions.
fn points_along(polys: &[Vec<P>], fractions: &[f64]) -> Vec<P> {
    let total: f64 = polys
        .iter()
        .flat_map(|r| r.windows(2).map(|w| w[0].dist(w[1])))
        .sum();
    if total <= 0.0 {
        return Vec::new();
    }
    fractions
        .iter()
        .filter_map(|t| {
            let mut target = total * t;
            for r in polys {
                for w in r.windows(2) {
                    let l = w[0].dist(w[1]);
                    if target <= l && l > 0.0 {
                        return Some(w[0].lerp(w[1], target / l));
                    }
                    target -= l;
                }
            }
            None
        })
        .collect()
}

fn best_spot(obs: &Obstacles, bounds: &Rect, cands: &[(P, Anchor)], label: &str, size: f64) -> (P, Anchor) {
    let mut best: Option<(f64, P, Anchor)> = None;
    for &(pos, anchor) in cands {
        let s = obs.score(&text_rect(pos, label, size, anchor), bounds);
        if best.is_none_or(|(bs, _, _)| s < bs) {
            best = Some((s, pos, anchor));
        }
    }
    best.map_or((p(0.0, 0.0), Anchor::Start), |(_, q, a)| (q, a))
}

pub fn render(spec: &CoordinateSpec) -> Result<RenderedDiagram, DiagramError> {
    validate_spec(spec)?;
    let xs = spec.x_max - spec.x_min;
    let ys = spec.y_max - spec.y_min;
    let (ux, uy) = units(xs, ys);
    let plot = Plot {
        x_min: spec.x_min,
        y_max: spec.y_max,
        ux,
        uy,
        w: xs * ux,
        h: ys * uy,
    };
    let bounds = plot.rect();
    let mut svg = Svg::new();
    svg.include(p(0.0, 0.0));
    svg.include(p(plot.w, plot.h));
    let mut obs = Obstacles::default();

    let x_label_px = [spec.x_min, spec.x_max]
        .iter()
        .map(|v| text_metrics(&hu(v.trunc()), SMALL).0)
        .fold(0.0, f64::max)
        + 8.0;
    let (xt, xl) = match spec.x_step {
        Some(k) => {
            let widest = multiples(spec.x_min, spec.x_max, k)
                .iter()
                .map(|v| text_metrics(&hu(*v), SMALL).0)
                .fold(0.0, f64::max);
            custom_steps(k, ux, (widest + 8.0).max(14.0))
        }
        None => steps(ux, x_label_px.max(14.0)),
    };
    let (yt, yl) = match spec.y_step {
        Some(k) => custom_steps(k, uy, 20.0),
        None => steps(uy, 20.0),
    };
    let x_ticks = multiples(spec.x_min, spec.x_max, xt);
    let y_ticks = multiples(spec.y_min, spec.y_max, yt);

    draw_hatches(spec, &plot, &bounds, &mut svg);

    // Grid.
    if spec.grid {
        let gs = Stroke {
            color: GRID,
            width: 0.5,
            dash: None,
        };
        for &x in &x_ticks {
            let sx = plot.s(x, 0.0).x;
            svg.line(p(sx, 0.0), p(sx, plot.h), &gs);
        }
        for &y in &y_ticks {
            let sy = plot.s(0.0, y).y;
            svg.line(p(0.0, sy), p(plot.w, sy), &gs);
        }
    }

    // Axes.
    let ax0 = 0.0_f64.clamp(spec.x_min, spec.x_max);
    let ay0 = 0.0_f64.clamp(spec.y_min, spec.y_max);
    let origin = plot.s(ax0, ay0);
    let axis = Stroke::solid(1.2);
    let x_tip = p(plot.w + ARROW_EXT, origin.y);
    let y_tip = p(origin.x, -ARROW_EXT);
    svg.line(p(0.0, origin.y), x_tip - p(4.0, 0.0), &axis);
    svg.line(p(origin.x, plot.h), y_tip + p(0.0, 4.0), &axis);
    svg.arrow(x_tip, p(1.0, 0.0), 9.0, 3.5);
    svg.arrow(y_tip, p(0.0, -1.0), 9.0, 3.5);
    obs.segs.push((p(0.0, origin.y), x_tip));
    obs.segs.push((p(origin.x, plot.h), y_tip));
    if spec.x_title.trim().is_empty() {
        obs.rects
            .push(svg.text(p(x_tip.x - 2.0, origin.y - 8.0), "x", LABEL, Anchor::Middle));
    } else {
        // Titles are words and units (`idő (perc)`, `út (m)`): upright, not italic variables.
        let r = svg.upright(|svg| {
            svg.text(
                p(x_tip.x + 2.0, origin.y - 8.0),
                spec.x_title.trim(),
                LABEL,
                Anchor::End,
            )
        });
        obs.rects.push(r);
    }
    if spec.y_title.trim().is_empty() {
        obs.rects
            .push(svg.text(p(origin.x + 8.0, y_tip.y + 9.0), "y", LABEL, Anchor::Start));
    } else {
        let r = svg.upright(|svg| {
            svg.text(
                p(origin.x + 8.0, y_tip.y + 9.0),
                spec.y_title.trim(),
                LABEL,
                Anchor::Start,
            )
        });
        obs.rects.push(r);
    }
    let show_origin = spec.x_min <= 0.0 && spec.x_max >= 0.0 && spec.y_min <= 0.0 && spec.y_max >= 0.0;
    if show_origin {
        obs.rects
            .push(svg.text(p(origin.x - 5.0, origin.y + 15.0), "O", LABEL - 1.0, Anchor::End));
    }

    // Ticks and tick labels.
    let tick = Stroke::solid(1.0);
    for &x in &x_ticks {
        let sx = plot.s(x, 0.0).x;
        if (sx - origin.x).abs() < 0.5 {
            continue;
        }
        svg.line(p(sx, origin.y - 3.0), p(sx, origin.y + 3.0), &tick);
        let li = (x / xl).round();
        if spec.tick_labels && (x / xl - li).abs() < 1e-9 && !(show_origin && x == 0.0) {
            obs.rects
                .push(svg.text(p(sx, origin.y + 15.0), &hu(x), SMALL, Anchor::Middle));
        }
    }
    for &y in &y_ticks {
        let sy = plot.s(0.0, y).y;
        if (sy - origin.y).abs() < 0.5 {
            continue;
        }
        svg.line(p(origin.x - 3.0, sy), p(origin.x + 3.0, sy), &tick);
        let li = (y / yl).round();
        if spec.tick_labels && (y / yl - li).abs() < 1e-9 && !(show_origin && y == 0.0) {
            obs.rects
                .push(svg.text(p(origin.x - 6.0, sy + 4.0), &hu(y), SMALL, Anchor::End));
        }
    }

    let objects = draw_objects(spec, &plot, &bounds, &mut svg, &mut obs);

    // Curves.
    let mut curves = Vec::new();
    let mut ends: Vec<(P, bool)> = Vec::new();
    for fp in &spec.functions {
        let style = fp.line.unwrap_or(if fp.dashed {
            LineStyle::Dashed
        } else {
            LineStyle::Solid
        });
        let stroke = line_stroke(style, 1.6);
        let mut polys = Vec::new();
        for part in parts(fp) {
            polys.extend(clip_runs(
                &trace(part.family, &plot, spec.y_min, part.lo, part.hi),
                &bounds,
            ));
            if let Some(d) = part.domain {
                for e in [d.from, d.to].into_iter().flatten() {
                    if let Some(q) = end_point(part.family, e.value, &plot, &bounds) {
                        ends.push((q, e.closed));
                    }
                }
            }
        }
        for poly in &polys {
            svg.polyline(poly, &stroke);
            obs.add_polyline(poly);
        }
        curves.push(polys);
    }
    // Domain ends: empty dots first, so a filled dot at the same place wins.
    ends.sort_by_key(|e| e.1);
    for &(q, closed) in &ends {
        if closed {
            svg.dot(q, 2.6);
        } else {
            svg.hollow(q, 2.8);
        }
        obs.rects.push(Rect {
            x0: q.x - 3.5,
            y0: q.y - 3.5,
            x1: q.x + 3.5,
            y1: q.y + 3.5,
        });
    }

    // Points: teacher-defined first, then automatic key points (deduplicated in screen space).
    let mut dots: Vec<P> = Vec::new();
    let mut labelled = Vec::new();
    for mp in &spec.points {
        let q = plot.s(mp.x, mp.y);
        if !bounds.inflate(0.5).contains(q) {
            continue;
        }
        dots.push(q);
        let mut text = mp.label.trim().to_owned();
        if mp.show_coords {
            text.push_str(&format!("({}; {})", hu(mp.x), hu(mp.y)));
        }
        if !text.is_empty() {
            labelled.push((q, text));
        }
    }
    if spec.auto_key_points {
        for (x, y) in key_points(spec) {
            let q = plot.s(x, y);
            if dots.iter().all(|d| d.dist(q) > 3.0) && ends.iter().all(|e| e.0.dist(q) > 3.0) {
                dots.push(q);
            }
        }
    }
    for &d in &dots {
        svg.dot(d, 2.6);
        obs.rects.push(Rect {
            x0: d.x - 3.0,
            y0: d.y - 3.0,
            x1: d.x + 3.0,
            y1: d.y + 3.0,
        });
    }
    for (q, text) in &labelled {
        let cands = [
            (q.x + 5.0, q.y - 6.0, Anchor::Start),
            (q.x - 5.0, q.y - 6.0, Anchor::End),
            (q.x + 5.0, q.y + 16.0, Anchor::Start),
            (q.x - 5.0, q.y + 16.0, Anchor::End),
        ]
        .map(|(x, y, a)| (p(x, y), a));
        let (pos, anchor) = best_spot(&obs, &bounds, &cands, text, LABEL);
        obs.rects.push(svg.text(pos, text, LABEL, anchor));
    }

    // Formula labels.
    let mut formulas = Vec::new();
    for (fp, polys) in spec.functions.iter().zip(&curves) {
        let text = formula(&fp.name, &fp.family);
        formulas.push(match fp.family {
            FunctionFamily::Piecewise { .. } => format!("{} (szakaszonként megadott függvény)", plain(&text))
                .trim()
                .to_owned(),
            FunctionFamily::ThroughPoints { .. } => format!("{} (pontokon átmenő görbe)", plain(&text))
                .trim()
                .to_owned(),
            _ => plain(&text),
        });
        if !fp.show_label || text.is_empty() {
            continue;
        }
        let mut cands = Vec::new();
        for q in points_along(polys, &[0.9, 0.78, 0.65, 0.5, 0.35, 0.2, 0.08]) {
            for (dx, dy, a) in [
                (-6.0, -8.0, Anchor::End),
                (6.0, -8.0, Anchor::Start),
                (6.0, 18.0, Anchor::Start),
                (-6.0, 18.0, Anchor::End),
            ] {
                cands.push((p(q.x + dx, q.y + dy), a));
            }
        }
        if cands.is_empty() {
            continue;
        }
        let (pos, anchor) = best_spot(&obs, &bounds, &cands, &text, LABEL);
        obs.rects.push(svg.text(pos, &text, LABEL, anchor));
    }

    let mut alt_hu = if formulas.is_empty() {
        format!(
            "Koordináta-rendszer (x: {} … {}, y: {} … {})",
            hu(spec.x_min),
            hu(spec.x_max),
            hu(spec.y_min),
            hu(spec.y_max)
        )
    } else {
        format!("Koordináta-rendszer: {}", formulas.join("; "))
    };
    if !objects.is_empty() {
        alt_hu.push_str(if formulas.is_empty() { ": " } else { "; " });
        alt_hu.push_str(&objects.join(", "));
    }
    let (svg, width, height) = svg.finish(8.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu,
    })
}

/// Screen position of a domain end (the one-sided limit when the family is undefined exactly there).
fn end_point(f: &FunctionFamily, x: f64, plot: &Plot, bounds: &Rect) -> Option<P> {
    let x_max = plot.wx(plot.w);
    if x < plot.x_min - 1e-9 || x > x_max + 1e-9 {
        return None;
    }
    let d = 1e-9 * (1.0 + x.abs());
    let y = eval(f, x).or_else(|| eval(f, x + d)).or_else(|| eval(f, x - d))?;
    let q = plot.s(x, y);
    bounds.inflate(0.5).contains(q).then_some(q)
}

/// One clipping half-plane: inside test and edge intersection.
type ClipEdge = (fn(P, &Rect) -> bool, fn(P, P, &Rect) -> P);

/// Sutherland–Hodgman: clips a polygon to `r`.
fn clip_polygon(pts: &[P], r: &Rect) -> Vec<P> {
    let mut out = pts.to_vec();
    let edges: [ClipEdge; 4] = [
        (
            |q, r| q.x >= r.x0,
            |a, b, r| a.lerp(b, (r.x0 - a.x) / (b.x - a.x)),
        ),
        (
            |q, r| q.x <= r.x1,
            |a, b, r| a.lerp(b, (r.x1 - a.x) / (b.x - a.x)),
        ),
        (
            |q, r| q.y >= r.y0,
            |a, b, r| a.lerp(b, (r.y0 - a.y) / (b.y - a.y)),
        ),
        (
            |q, r| q.y <= r.y1,
            |a, b, r| a.lerp(b, (r.y1 - a.y) / (b.y - a.y)),
        ),
    ];
    for (inside, cut) in edges {
        let src = std::mem::take(&mut out);
        for (i, &cur) in src.iter().enumerate() {
            let prev = src[(i + src.len() - 1) % src.len()];
            match (inside(prev, r), inside(cur, r)) {
                (true, true) => out.push(cur),
                (true, false) => out.push(cut(prev, cur, r)),
                (false, true) => {
                    out.push(cut(prev, cur, r));
                    out.push(cur);
                }
                (false, false) => {}
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

/// A label beside a drawn polyline: candidates at the given arc-length fractions, both sides.
fn label_along(
    svg: &mut Svg,
    obs: &mut Obstacles,
    bounds: &Rect,
    polys: &[Vec<P>],
    fractions: &[f64],
    text: &str,
) {
    let mut cands = Vec::new();
    for q in points_along(polys, fractions) {
        for (dx, dy, a) in [
            (6.0, -7.0, Anchor::Start),
            (-6.0, -7.0, Anchor::End),
            (6.0, 16.0, Anchor::Start),
            (-6.0, 16.0, Anchor::End),
        ] {
            cands.push((p(q.x + dx, q.y + dy), a));
        }
    }
    if cands.is_empty() {
        return;
    }
    let (pos, anchor) = best_spot(obs, bounds, &cands, text, LABEL);
    obs.rects.push(svg.text(pos, text, LABEL, anchor));
}

/// Vector names get an arrow over them (`v` → v⃗, `AB` → AB⃗) unless the teacher's text already has markup.
fn vector_label(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() || s.contains('\\') {
        s.to_owned()
    } else if s.chars().count() == 1 {
        format!("\\vec{{{s}}}")
    } else {
        format!("\\overrightarrow{{{s}}}")
    }
}

fn counted(n: usize, word: &str) -> Option<String> {
    (n > 0).then(|| format!("{n} {word}"))
}

/// Hatching of the polygons that ask for it, drawn first so that the grid, axes and labels stay on top.
fn draw_hatches(spec: &CoordinateSpec, plot: &Plot, bounds: &Rect, svg: &mut Svg) {
    if !spec.polygons.iter().any(|g| g.hatch) {
        return;
    }
    let id = format!("hmq{:08x}", fnv(&serde_json::to_string(spec).unwrap_or_default()));
    for (i, g) in spec.polygons.iter().enumerate().filter(|(_, g)| g.hatch) {
        let screen: Vec<P> = g.points.iter().map(|q| plot.s(q[0], q[1])).collect();
        let clipped = clip_polygon(&screen, bounds);
        if clipped.len() < 3 {
            continue;
        }
        let mut ext = Rect::empty();
        let mut d = String::new();
        for (k, q) in clipped.iter().enumerate() {
            ext.include(*q);
            d.push_str(&format!(
                "{}{},{} ",
                if k == 0 { 'M' } else { 'L' },
                c(q.x),
                c(q.y)
            ));
        }
        d.push('Z');
        fill_region(svg, &format!("{id}-p{i}"), &d, &ext, Fill::Diagonal);
    }
}

/// Lines, segments, polygon outlines, circles and vectors (below the function graphs). Returns the alt-text phrases.
fn draw_objects(
    spec: &CoordinateSpec,
    plot: &Plot,
    bounds: &Rect,
    svg: &mut Svg,
    obs: &mut Obstacles,
) -> Vec<String> {
    let thin = 1.3;
    let s = |q: [f64; 2]| plot.s(q[0], q[1]);
    for g in &spec.polygons {
        let screen: Vec<P> = g.points.iter().map(|q| s(*q)).collect();
        let clipped = clip_polygon(&screen, bounds);
        if clipped.len() < 3 {
            continue;
        }
        // Stroke only the real sides: a clipped polygon's cut along the plot border is not a side.
        let mut ring = screen.clone();
        ring.push(screen[0]);
        let inside = screen.iter().all(|q| bounds.contains(*q));
        let runs = if inside {
            vec![ring]
        } else {
            clip_runs(&[ring], bounds)
        };
        for run in runs.iter().filter(|r| r.len() >= 2) {
            svg.polyline(run, &Stroke::solid(thin));
            obs.add_polyline(run);
        }
        let n = screen.len() as f64;
        let centroid = screen.iter().fold(p(0.0, 0.0), |a, q| a + *q * (1.0 / n));
        for (q, name) in screen.iter().zip(&g.vertex_labels) {
            let name = name.trim();
            if name.is_empty() || !bounds.inflate(0.5).contains(*q) {
                continue;
            }
            let dir = (*q - centroid).norm();
            let cands = [
                (*q + dir * 10.0 + p(0.0, 4.0), Anchor::Middle),
                (p(q.x + 5.0, q.y - 6.0), Anchor::Start),
                (p(q.x - 5.0, q.y - 6.0), Anchor::End),
                (p(q.x + 5.0, q.y + 16.0), Anchor::Start),
                (p(q.x - 5.0, q.y + 16.0), Anchor::End),
            ];
            let (pos, anchor) = best_spot(obs, bounds, &cands, name, LABEL);
            obs.rects.push(svg.text(pos, name, LABEL, anchor));
        }
    }
    for k in &spec.circles {
        let ctr = s(k.center);
        let (rx, ry) = (k.r * plot.ux, k.r * plot.uy);
        let ring: Vec<P> = (0..=144)
            .map(|j| {
                let t = std::f64::consts::TAU * f64::from(j) / 144.0;
                p(ctr.x + rx * t.cos(), ctr.y - ry * t.sin())
            })
            .collect();
        let stroke = line_stroke(k.style, thin);
        let inside = Rect {
            x0: ctr.x - rx,
            y0: ctr.y - ry,
            x1: ctr.x + rx,
            y1: ctr.y + ry,
        }
        .within(bounds);
        let polys = if inside {
            svg.ellipse(ctr, rx, ry, &stroke, "none");
            vec![ring]
        } else {
            let polys = clip_runs(&[ring], bounds);
            for poly in &polys {
                svg.polyline(poly, &stroke);
            }
            polys
        };
        for poly in &polys {
            obs.add_polyline(poly);
        }
        if k.show_center && bounds.inflate(0.5).contains(ctr) {
            svg.dot(ctr, 2.6);
        }
        if !k.label.trim().is_empty() {
            label_along(
                svg,
                obs,
                bounds,
                &polys,
                &[0.125, 0.375, 0.625, 0.875],
                k.label.trim(),
            );
        }
    }
    for l in &spec.lines {
        let (a0, a1) = if l.b.abs() > 1e-12 {
            let x0 = spec.x_min - 1.0;
            let x1 = spec.x_max + 1.0;
            (
                plot.s(x0, (l.c - l.a * x0) / l.b),
                plot.s(x1, (l.c - l.a * x1) / l.b),
            )
        } else {
            let x = l.c / l.a;
            (plot.s(x, spec.y_min - 1.0), plot.s(x, spec.y_max + 1.0))
        };
        let Some((q0, q1)) = clip_segment(a0, a1, bounds) else {
            continue;
        };
        let poly = vec![q0, q1];
        svg.polyline(&poly, &line_stroke(l.style, thin));
        obs.add_polyline(&poly);
        if !l.label.trim().is_empty() {
            label_along(
                svg,
                obs,
                bounds,
                &[poly],
                &[0.92, 0.08, 0.75, 0.25],
                l.label.trim(),
            );
        }
    }
    for g in &spec.segments {
        let Some((q0, q1)) = clip_segment(s(g.from), s(g.to), bounds) else {
            continue;
        };
        let poly = vec![q0, q1];
        svg.polyline(&poly, &line_stroke(g.style, thin));
        obs.add_polyline(&poly);
        if g.endpoints {
            for q in [s(g.from), s(g.to)] {
                if bounds.inflate(0.5).contains(q) {
                    svg.dot(q, 2.6);
                }
            }
        }
        if !g.label.trim().is_empty() {
            label_along(svg, obs, bounds, &[poly], &[0.5, 0.3, 0.7], g.label.trim());
        }
    }
    for v in &spec.vectors {
        let from = s(v.from.unwrap_or([0.0, 0.0]));
        let to = s(v.to);
        let Some((q0, q1)) = clip_segment(from, to, bounds) else {
            continue;
        };
        let stroke = Stroke::solid(1.4);
        if q1.dist(to) < 1e-6 {
            vector_arrow(svg, q0, q1, &stroke);
        } else {
            svg.line(q0, q1, &stroke);
        }
        let poly = vec![q0, q1];
        obs.add_polyline(&poly);
        let text = vector_label(&v.label);
        if !text.is_empty() {
            label_along(svg, obs, bounds, &[poly], &[0.5, 0.35, 0.65], &text);
        }
    }
    [
        counted(spec.lines.len(), "egyenes"),
        counted(spec.segments.len(), "szakasz"),
        counted(spec.polygons.len(), "sokszög"),
        counted(spec.circles.len(), "kör"),
        counted(spec.vectors.len(), "vektor"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FunctionPlot, MarkedPoint};

    fn spec(fs: Vec<FunctionFamily>) -> CoordinateSpec {
        CoordinateSpec {
            x_min: -5.0,
            x_max: 5.0,
            y_min: -5.0,
            y_max: 5.0,
            grid: true,
            tick_labels: true,
            functions: fs
                .into_iter()
                .map(|family| FunctionPlot {
                    name: "f".into(),
                    family,
                    dashed: false,
                    show_label: true,
                    domain: None,
                    line: None,
                })
                .collect(),
            points: vec![MarkedPoint {
                x: 1.0,
                y: 1.0,
                label: "P".into(),
                show_coords: true,
            }],
            auto_key_points: true,
            ..Default::default()
        }
    }

    #[test]
    fn key_points_found() {
        let s = spec(vec![
            FunctionFamily::Quadratic {
                a: 1.0,
                b: 0.0,
                c: -4.0,
            },
            FunctionFamily::Linear { m: 2.0, b: -3.0 },
        ]);
        let kp = key_points(&s);
        let has = |x: f64, y: f64| {
            kp.iter()
                .any(|&(a, b)| (a - x).abs() < 1e-6 && (b - y).abs() < 1e-6)
        };
        assert!(has(2.0, 0.0) && has(-2.0, 0.0) && has(0.0, -4.0) && has(1.5, 0.0));
        // x² − 4 = 2x − 3 → x = 1 ± √2
        assert!(has(1.0 - 2f64.sqrt(), -2.0 * 2f64.sqrt() - 1.0));
    }

    #[test]
    fn tangent_root_and_identical_functions() {
        let s = spec(vec![FunctionFamily::Quadratic {
            a: 1.0,
            b: -2.0,
            c: 1.0,
        }]);
        assert!(
            key_points(&s)
                .iter()
                .any(|&(x, y)| (x - 1.0).abs() < 1e-4 && y.abs() < 1e-9)
        );
        let same = FunctionFamily::Linear { m: 1.0, b: 0.0 };
        let s = spec(vec![same.clone(), same]);
        assert!(key_points(&s).len() < 5);
    }

    #[test]
    fn invalid() {
        let mut s = spec(vec![]);
        s.x_max = -6.0;
        assert_eq!(render(&s).unwrap_err(), DiagramError::InvalidRange);
        let s = spec(vec![FunctionFamily::Linear { m: 1.0, b: 0.0 }; 7]);
        assert_eq!(render(&s).unwrap_err(), DiagramError::InvalidCount);
    }
}
