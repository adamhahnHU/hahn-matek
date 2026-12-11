//! H. Plane geometry construction scene (ADR-023).
//!
//! Points form a construction DAG evaluated in list order (no constraint solver): free points, midpoints, points on
//! segments and circles, intersections, feet of perpendiculars, rotations, translations and regular-polygon
//! vertices. Objects are drawn from the evaluated points. Scene units are arbitrary with y pointing up; the scene is
//! scaled to the print width (default 80 mm) like the chart and graph kinds (ADR-021 §5). Lines and rays are
//! clipped to the figure's frame plus a margin.

use std::collections::HashMap;

use crate::draw::{self, LabelPlacer, widest_gap};
use crate::geom::{P, Rect, clip_segment, foot, p};
use crate::num::c;
use crate::spec::is_blank;
use crate::svg::{self, LABEL, SMALL, Stroke, Svg};
use crate::{
    ConstructionFailure as Cf, DiagramError, DimensionKind, Fill, GeoObject, GeoShape, GeoStyle,
    GeometryFrame, GeometrySpec, HitKind, HitRegion, PointDef, RenderOpts, RenderedDiagram,
};

const PX_MM: f64 = 96.0 / 25.4;
const DEFAULT_WIDTH_MM: f64 = 80.0;
/// Room for labels on both sides of the figure.
const SIDE_ROOM: f64 = 20.0;
pub const MAX_POINTS: usize = 60;
pub const MAX_OBJECTS: usize = 120;
const MAX_POLYGON_N: u32 = 20;
const SCHEMATIC_NOTE: &str = "Az ábra nem méretarányos.";

fn failed(id: &str, reason: Cf) -> DiagramError {
    DiagramError::ConstructionFailed {
        id: id.trim().to_owned(),
        reason,
    }
}

fn unknown(id: &str) -> DiagramError {
    DiagramError::UnknownReference {
        id: id.trim().to_owned(),
    }
}

/// The id an error names for object `i`: its own id, or `object:<i>` when it has none.
fn object_ref(spec: &GeometrySpec, i: usize) -> String {
    let id = spec.objects[i].id.trim();
    if id.is_empty() {
        format!("object:{i}")
    } else {
        id.to_owned()
    }
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

/// Evaluated points by id, filled step by step.
struct Known<'a> {
    pos: Vec<P>,
    index: HashMap<&'a str, usize>,
}

impl<'a> Known<'a> {
    fn get(&self, id: &str) -> Result<P, DiagramError> {
        self.index
            .get(id.trim())
            .map(|&i| self.pos[i])
            .ok_or_else(|| unknown(id))
    }
}

enum Curve {
    Line(P, P),
    Circle(P, f64),
}

fn object<'s>(spec: &'s GeometrySpec, id: &str) -> Result<&'s GeoObject, DiagramError> {
    let id = id.trim();
    if id.is_empty() {
        return Err(unknown(id));
    }
    spec.objects
        .iter()
        .find(|o| o.id.trim() == id)
        .ok_or_else(|| unknown(id))
}

/// Circle centre and radius of a circle object (`at` names the failing step).
fn circle_of(o: &GeoObject, k: &Known, at: &str) -> Result<(P, f64), DiagramError> {
    let GeoShape::Circle { center, through, r } = &o.shape else {
        return Err(failed(at, Cf::WrongObject));
    };
    let c0 = k.get(center)?;
    let r = match (through, r) {
        (Some(t), None) => c0.dist(k.get(t)?),
        (None, Some(r)) if r.is_finite() && *r > 0.0 => *r,
        _ => return Err(failed(at, Cf::BadParameter)),
    };
    if r < 1e-9 {
        return Err(failed(at, Cf::Degenerate));
    }
    Ok((c0, r))
}

fn line_of(o: &GeoObject, k: &Known, at: &str) -> Result<(P, P), DiagramError> {
    let (a, b) = match &o.shape {
        GeoShape::Segment { a, b } | GeoShape::Ray { a, b } | GeoShape::Line { a, b } => {
            (k.get(a)?, k.get(b)?)
        }
        _ => return Err(failed(at, Cf::WrongObject)),
    };
    if a.dist(b) < 1e-9 {
        return Err(failed(at, Cf::Degenerate));
    }
    Ok((a, b))
}

fn curve_of(o: &GeoObject, k: &Known, at: &str) -> Result<Curve, DiagramError> {
    match o.shape {
        GeoShape::Circle { .. } => circle_of(o, k, at).map(|(c0, r)| Curve::Circle(c0, r)),
        _ => line_of(o, k, at).map(|(a, b)| Curve::Line(a, b)),
    }
}

fn line_line(a1: P, b1: P, a2: P, b2: P) -> Option<P> {
    let (d1, d2) = (b1 - a1, b2 - a2);
    let den = d1.cross(d2);
    if den.abs() <= 1e-9 * d1.len() * d2.len() {
        return None;
    }
    let t = (a2 - a1).cross(d2) / den;
    Some(a1 + d1 * t)
}

/// Both intersections of line `a`→`b` with a circle, ordered along `a → b`.
fn line_circle(a: P, b: P, c0: P, r: f64) -> Option<[P; 2]> {
    let d = b - a;
    let f = a - c0;
    let qa = d.dot(d);
    let qb = 2.0 * f.dot(d);
    let qc = f.dot(f) - r * r;
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < -1e-9 * qb.abs().max(qa * r * r).max(1e-12) {
        return None;
    }
    let s = disc.max(0.0).sqrt();
    let (t0, t1) = ((-qb - s) / (2.0 * qa), (-qb + s) / (2.0 * qa));
    Some([a + d * t0, a + d * t1])
}

/// Both intersections of two circles: the one left of the centre line `c1 → c2` first.
fn circle_circle(c1: P, r1: f64, c2: P, r2: f64) -> Option<[P; 2]> {
    let d = c1.dist(c2);
    if d < 1e-9 {
        return None;
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h2 = r1 * r1 - a * a;
    if h2 < -1e-9 * r1.max(r2).powi(2) {
        return None;
    }
    let u = (c2 - c1) * (1.0 / d);
    let base = c1 + u * a;
    let h = h2.max(0.0).sqrt();
    Some([base + u.perp() * h, base - u.perp() * h])
}

fn rotate(q: P, center: P, deg: f64) -> P {
    let (s, co) = deg.to_radians().sin_cos();
    let d = q - center;
    center + p(d.x * co - d.y * s, d.x * s + d.y * co)
}

fn eval_point(spec: &GeometrySpec, def: &PointDef, id: &str, k: &Known) -> Result<P, DiagramError> {
    let bad = || failed(id, Cf::BadParameter);
    let q = match def {
        PointDef::Free { x, y } => {
            if !finite(&[*x, *y]) {
                return Err(bad());
            }
            p(*x, *y)
        }
        PointDef::Midpoint { a, b } => k.get(a)?.mid(k.get(b)?),
        PointDef::OnSegment { a, b, t } => {
            if !t.is_finite() {
                return Err(bad());
            }
            k.get(a)?.lerp(k.get(b)?, *t)
        }
        PointDef::OnCircle { circle, angle_deg } => {
            if !angle_deg.is_finite() {
                return Err(bad());
            }
            let (c0, r) = circle_of(object(spec, circle)?, k, id)?;
            c0 + P::polar(angle_deg.to_radians()) * r
        }
        PointDef::Intersection { a, b, which } => {
            if *which > 1 {
                return Err(bad());
            }
            let (ca, cb) = (
                curve_of(object(spec, a)?, k, id)?,
                curve_of(object(spec, b)?, k, id)?,
            );
            let w = usize::from(*which);
            match (ca, cb) {
                (Curve::Line(a1, b1), Curve::Line(a2, b2)) => {
                    line_line(a1, b1, a2, b2).ok_or_else(|| failed(id, Cf::Parallel))?
                }
                (Curve::Line(a1, b1), Curve::Circle(c0, r)) | (Curve::Circle(c0, r), Curve::Line(a1, b1)) => {
                    line_circle(a1, b1, c0, r).ok_or_else(|| failed(id, Cf::NoIntersection))?[w]
                }
                (Curve::Circle(c1, r1), Curve::Circle(c2, r2)) => {
                    circle_circle(c1, r1, c2, r2).ok_or_else(|| failed(id, Cf::NoIntersection))?[w]
                }
            }
        }
        PointDef::Foot { p: q, line } => {
            let (a, b) = line_of(object(spec, line)?, k, id)?;
            foot(k.get(q)?, a, b).0
        }
        PointDef::Rotate {
            p: q,
            center,
            degrees,
        } => {
            if !degrees.is_finite() {
                return Err(bad());
            }
            rotate(k.get(q)?, k.get(center)?, *degrees)
        }
        PointDef::Translate { p: q, by } => {
            let o = object(spec, by)?;
            let GeoShape::Vector { from, to } = &o.shape else {
                return Err(failed(id, Cf::WrongObject));
            };
            k.get(q)? + (k.get(to)? - k.get(from)?)
        }
        PointDef::RegularPolygonVertex {
            center,
            r,
            n,
            k: i,
            start_deg,
        } => {
            if !(3..=MAX_POLYGON_N).contains(n) || i >= n || !finite(&[*r, *start_deg]) || *r <= 0.0 {
                return Err(bad());
            }
            let a = start_deg + 360.0 * f64::from(*i) / f64::from(*n);
            k.get(center)? + P::polar(a.to_radians()) * *r
        }
    };
    if !finite(&[q.x, q.y]) {
        return Err(bad());
    }
    Ok(q)
}

/// Every point's scene position, in list order. Also checks counts and ids.
pub fn evaluate(spec: &GeometrySpec) -> Result<Vec<P>, DiagramError> {
    if spec.points.is_empty() || spec.points.len() > MAX_POINTS || spec.objects.len() > MAX_OBJECTS {
        return Err(DiagramError::InvalidCount);
    }
    for (i, o) in spec.objects.iter().enumerate() {
        let id = o.id.trim();
        if !id.is_empty() && spec.objects[..i].iter().any(|u| u.id.trim() == id) {
            return Err(DiagramError::InvalidData);
        }
    }
    let mut k = Known {
        pos: Vec::with_capacity(spec.points.len()),
        index: HashMap::new(),
    };
    for pt in &spec.points {
        let id = pt.id.trim();
        if id.is_empty() || k.index.contains_key(id) || spec.objects.iter().any(|o| o.id.trim() == id) {
            return Err(DiagramError::InvalidData);
        }
        // A missing reference is reported on the step that refers to it.
        let q = eval_point(spec, &pt.def, id, &k).map_err(|e| match e {
            DiagramError::UnknownReference { .. } => unknown(id),
            e => e,
        })?;
        k.index.insert(id, k.pos.len());
        k.pos.push(q);
    }
    Ok(k.pos)
}

/// Point indices an object uses, checked to exist; `Text` uses none.
fn object_points(
    spec: &GeometrySpec,
    i: usize,
    index: &HashMap<&str, usize>,
) -> Result<Vec<usize>, DiagramError> {
    let o = &spec.objects[i];
    let at = object_ref(spec, i);
    let ids: Vec<&String> = match &o.shape {
        GeoShape::Segment { a, b }
        | GeoShape::Ray { a, b }
        | GeoShape::Line { a, b }
        | GeoShape::EqualTicks { a, b, .. }
        | GeoShape::ParallelMarks { a, b, .. }
        | GeoShape::Dimension { a, b, .. } => vec![a, b],
        GeoShape::Vector { from, to } => vec![from, to],
        GeoShape::Polygon { points } | GeoShape::Hatch { points } => {
            if points.len() < 3 {
                return Err(failed(&at, Cf::BadParameter));
            }
            points.iter().collect()
        }
        GeoShape::Circle { center, through, r } => {
            match (through, r) {
                (Some(_), None) => {}
                (None, Some(r)) if r.is_finite() && *r > 0.0 => {}
                _ => return Err(failed(&at, Cf::BadParameter)),
            }
            std::iter::once(center).chain(through).collect()
        }
        GeoShape::Arc { center, from, to } | GeoShape::Sector { center, from, to } => vec![center, from, to],
        GeoShape::AngleMark { vertex, from, to, .. } | GeoShape::RightAngle { vertex, from, to } => {
            vec![vertex, from, to]
        }
        GeoShape::Text { x, y } => {
            if !finite(&[*x, *y]) {
                return Err(failed(&at, Cf::BadParameter));
            }
            Vec::new()
        }
    };
    let counts_ok = match &o.shape {
        GeoShape::AngleMark { arcs: n, .. } => (0..=3).contains(n),
        GeoShape::EqualTicks { count: n, .. } | GeoShape::ParallelMarks { count: n, .. } => {
            (1..=3).contains(n)
        }
        _ => true,
    };
    if !counts_ok {
        return Err(failed(&at, Cf::BadParameter));
    }
    ids.into_iter()
        .map(|id| index.get(id.trim()).copied().ok_or_else(|| unknown(&at)))
        .collect()
}

fn stroke(style: GeoStyle) -> Stroke {
    match style {
        GeoStyle::Main | GeoStyle::Hidden => svg::MAIN,
        GeoStyle::Thin => svg::THIN,
        GeoStyle::Dashed => Stroke::dashed(1.1),
    }
}

/// Counter-clockwise (scene) sweep in radians from direction `u` to direction `v`, in [0, 2π).
fn ccw_sweep(u: P, v: P) -> f64 {
    (v.y.atan2(v.x) - u.y.atan2(u.x)).rem_euclid(std::f64::consts::TAU)
}

/// Sample points of an arc around `c0` from `from` counter-clockwise to the ray toward `to` (scene).
fn arc_points(c0: P, from: P, to: P) -> Vec<P> {
    let r = c0.dist(from);
    let a0 = (from - c0).y.atan2((from - c0).x);
    let sweep = ccw_sweep(from - c0, to - c0);
    let n = ((sweep / 0.05).ceil() as usize).max(2);
    (0..=n)
        .map(|i| c0 + P::polar(a0 + sweep * i as f64 / n as f64) * r)
        .collect()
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

fn poly_path(pts: &[P]) -> String {
    let mut d = String::new();
    for (i, q) in pts.iter().enumerate() {
        d.push_str(if i == 0 { "M" } else { " L" });
        d.push_str(&format!("{},{}", c(q.x), c(q.y)));
    }
    d.push_str(" Z");
    d
}

/// A band of half-width `w` around the polyline (screen), as a closed path (hit region of a stroke).
fn band_path(pts: &[P], w: f64) -> String {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for (i, q) in pts.iter().enumerate() {
        let d = if i + 1 < pts.len() {
            pts[i + 1] - *q
        } else {
            *q - pts[i.saturating_sub(1)]
        };
        let n = d.norm().perp() * w;
        left.push(*q + n);
        right.push(*q - n);
    }
    right.reverse();
    left.extend(right);
    poly_path(&left)
}

/// Marks a stroke as an obstacle for label placement.
fn block_stroke(placer: &mut LabelPlacer, a: P, b: P) {
    let n = ((a.dist(b) / 8.0).ceil() as usize).max(1);
    for i in 0..=n {
        let q = a.lerp(b, i as f64 / n as f64);
        placer.block(Rect {
            x0: q.x - 2.0,
            y0: q.y - 2.0,
            x1: q.x + 2.0,
            y1: q.y + 2.0,
        });
    }
}

struct Drawn {
    svg: Svg,
    regions: Vec<HitRegion>,
    frame: GeometryFrame,
    alt: String,
}

/// Whether point `i` is printed: it has a dot or a visible object uses it.
fn visible_points(spec: &GeometrySpec, uses: &[Vec<usize>]) -> Vec<bool> {
    let mut vis: Vec<bool> = spec.points.iter().map(|q| q.dot).collect();
    for (o, used) in spec.objects.iter().zip(uses) {
        if !o.is_hidden() {
            for &i in used {
                vis[i] = true;
            }
        }
    }
    vis
}

fn draw(spec: &GeometrySpec, opts: &RenderOpts) -> Result<Drawn, DiagramError> {
    let scene = evaluate(spec)?;
    let index: HashMap<&str, usize> = spec
        .points
        .iter()
        .enumerate()
        .map(|(i, q)| (q.id.trim(), i))
        .collect();
    let uses = (0..spec.objects.len())
        .map(|i| object_points(spec, i, &index))
        .collect::<Result<Vec<_>, _>>()?;
    let visible = visible_points(spec, &uses);

    // Frame (scene units): visible points, circles, arcs and texts; lines and rays are clipped to it later.
    let mut bb = Rect::empty();
    for (i, q) in scene.iter().enumerate() {
        if visible[i] {
            bb.include(*q);
        }
    }
    for (o, used) in spec.objects.iter().zip(&uses) {
        if o.is_hidden() {
            continue;
        }
        let at = |k: usize| scene[used[k]];
        match &o.shape {
            GeoShape::Circle { r, .. } => {
                let rr = r.unwrap_or_else(|| at(0).dist(at(1)));
                bb.include(at(0) + p(rr, rr));
                bb.include(at(0) - p(rr, rr));
            }
            GeoShape::Arc { .. } | GeoShape::Sector { .. } => {
                for q in arc_points(at(0), at(1), at(2)) {
                    bb.include(q);
                }
            }
            GeoShape::Text { x, y } => bb.include(p(*x, *y)),
            _ => {}
        }
    }
    if bb.is_empty() {
        for q in &scene {
            bb.include(*q);
        }
    }
    let width_mm = opts
        .print_width_mm
        .filter(|w| w.is_finite())
        .unwrap_or(DEFAULT_WIDTH_MM)
        .clamp(30.0, 170.0);
    let w = (width_mm * PX_MM - 2.0 * SIDE_ROOM).max(40.0);
    let span = bb.w().max(bb.h());
    let s = if span > 1e-9 { w / span } else { 1.0 };
    let (cx, cy) = ((bb.x0 + bb.x1) / 2.0, (bb.y0 + bb.y1) / 2.0);
    let frame = GeometryFrame {
        scale: s,
        origin_x: -cx * s,
        origin_y: cy * s,
    };
    let to = |q: P| p((q.x - cx) * s, -(q.y - cy) * s);
    let pts: Vec<P> = scene.iter().map(|q| to(*q)).collect();
    // Screen frame for clipping lines and rays: the figure plus a margin.
    let margin = (span * s * 0.12).max(18.0);
    let clip = Rect {
        x0: (bb.x0 - cx) * s - margin,
        y0: -(bb.y1 - cy) * s - margin,
        x1: (bb.x1 - cx) * s + margin,
        y1: -(bb.y0 - cy) * s + margin,
    };
    let centroid = {
        let vis: Vec<P> = pts
            .iter()
            .zip(&visible)
            .filter(|(_, v)| **v)
            .map(|(q, _)| *q)
            .collect();
        if vis.is_empty() {
            p(0.0, 0.0)
        } else {
            vis.iter().fold(p(0.0, 0.0), |a, q| a + *q) * (1.0 / vis.len() as f64)
        }
    };
    let away = |q: P| {
        if q.dist(centroid) < 1e-6 {
            p(0.0, -1.0)
        } else {
            (q - centroid).norm()
        }
    };

    let blanks = spec.blank_labels.as_ref();
    let mut svg = Svg::new();
    let mut placer = LabelPlacer::new(None);
    let mut regions = Vec::new();
    // Directions of the strokes leaving each point (for its label).
    let mut incident: Vec<Vec<f64>> = vec![Vec::new(); pts.len()];
    let add_incident = |incident: &mut Vec<Vec<f64>>, i: usize, j: usize| {
        if pts[i].dist(pts[j]) > 1e-6 {
            incident[i].push((pts[j] - pts[i]).angle());
            incident[j].push((pts[i] - pts[j]).angle());
        }
    };
    // Object labels are placed after all strokes are known: (anchor, preferred direction, gap, text, blank).
    // Each label: candidate anchors `(at, preferred direction)` in order of preference, gap, text, blank.
    let mut labels: Vec<PendingLabel> = Vec::new();
    // Circle names: (centre, radius, text, blank), placed anywhere along the outline.
    let mut circle_labels: Vec<(P, f64, String, bool)> = Vec::new();

    // Pass 1: hatching under everything else.
    for (i, (o, used)) in spec.objects.iter().zip(&uses).enumerate() {
        if let GeoShape::Hatch { .. } = o.shape
            && !o.is_hidden()
        {
            let poly: Vec<P> = used.iter().map(|&k| pts[k]).collect();
            let mut ext = Rect::empty();
            for q in &poly {
                ext.include(*q);
            }
            draw::fill_region(
                &mut svg,
                &format!("geo-h{i}"),
                &poly_path(&poly),
                &ext,
                Fill::Diagonal,
            );
        }
    }

    // Pass 2: strokes.
    for (i, (o, used)) in spec.objects.iter().zip(&uses).enumerate() {
        if o.is_hidden() {
            continue;
        }
        let st = stroke(o.style);
        let at = |k: usize| pts[used[k]];
        let label = o.label.trim();
        let blank = !o.id.trim().is_empty() && is_blank(blanks, o.id.trim());
        let has_label = !label.is_empty() || blank;
        let hit_band = |q: &[P]| HitRegion {
            id: format!("object:{i}"),
            kind: HitKind::Object,
            path: band_path(q, 6.0),
        };
        match &o.shape {
            GeoShape::Segment { .. } => {
                let (a, b) = (at(0), at(1));
                svg.line(a, b, &st);
                block_stroke(&mut placer, a, b);
                add_incident(&mut incident, used[0], used[1]);
                if has_label {
                    let n = (b - a).norm().perp();
                    let n = if n.dot(a.mid(b) - centroid) < 0.0 { -n } else { n };
                    labels.push((along(a, b, n), 3.0, label.to_owned(), blank));
                }
                regions.push(hit_band(&[a, b]));
            }
            GeoShape::Ray { .. } | GeoShape::Line { .. } => {
                let (a, b) = (at(0), at(1));
                let d = (b - a).norm() * (4.0 * (clip.w() + clip.h()));
                let start = if matches!(o.shape, GeoShape::Line { .. }) {
                    a - d
                } else {
                    a
                };
                if let Some((u, v)) = clip_segment(start, b + d, &clip) {
                    svg.line(u, v, &st);
                    block_stroke(&mut placer, u, v);
                    if has_label {
                        let end = v + (u - v).norm() * 10.0;
                        labels.push((vec![(end, (v - u).norm().perp())], 4.0, label.to_owned(), blank));
                    }
                    regions.push(hit_band(&[u, v]));
                }
                add_incident(&mut incident, used[0], used[1]);
            }
            GeoShape::Polygon { .. } => {
                let poly: Vec<P> = used.iter().map(|&k| pts[k]).collect();
                svg.polygon(&poly, &st, "none");
                for k in 0..used.len() {
                    let (a, b) = (used[k], used[(k + 1) % used.len()]);
                    block_stroke(&mut placer, pts[a], pts[b]);
                    add_incident(&mut incident, a, b);
                }
                if has_label {
                    let m = poly.iter().fold(p(0.0, 0.0), |acc, q| acc + *q) * (1.0 / poly.len() as f64);
                    labels.push((vec![(m, p(0.0, 0.0))], 0.0, label.to_owned(), blank));
                }
                let mut ring = poly.clone();
                ring.push(poly[0]);
                regions.push(hit_band(&ring));
            }
            GeoShape::Circle { r, .. } => {
                let c0 = at(0);
                let rr = r.map_or_else(|| c0.dist(at(1)), |r| r * s);
                svg.circle(c0, rr, &st, "none");
                let ring: Vec<P> = (0..=48)
                    .map(|k| c0 + P::polar(std::f64::consts::TAU * f64::from(k) / 48.0) * rr)
                    .collect();
                for w in ring.windows(2) {
                    block_stroke(&mut placer, w[0], w[1]);
                }
                if has_label {
                    circle_labels.push((c0, rr, label.to_owned(), blank));
                }
                regions.push(hit_band(&ring));
            }
            GeoShape::Arc { .. } | GeoShape::Sector { .. } => {
                let (k0, k1, k2) = (used[0], used[1], used[2]);
                if scene[k0].dist(scene[k1]) < 1e-9 || scene[k0].dist(scene[k2]) < 1e-9 {
                    return Err(failed(&object_ref(spec, i), Cf::Degenerate));
                }
                let mut arc: Vec<P> = arc_points(scene[k0], scene[k1], scene[k2])
                    .into_iter()
                    .map(to)
                    .collect();
                if matches!(o.shape, GeoShape::Sector { .. }) {
                    arc.insert(0, pts[k0]);
                    arc.push(pts[k0]);
                }
                svg.polyline(&arc, &st);
                for w in arc.windows(2) {
                    block_stroke(&mut placer, w[0], w[1]);
                }
                if has_label {
                    let mid = arc[arc.len() / 2];
                    labels.push((vec![(mid, (mid - pts[k0]).norm())], 3.0, label.to_owned(), blank));
                }
                regions.push(hit_band(&arc));
            }
            GeoShape::Vector { .. } => {
                let (a, b) = (at(0), at(1));
                if a.dist(b) < 1e-6 {
                    return Err(failed(&object_ref(spec, i), Cf::Degenerate));
                }
                draw::vector_arrow(&mut svg, a, b, &st);
                block_stroke(&mut placer, a, b);
                add_incident(&mut incident, used[0], used[1]);
                if has_label {
                    // Left of the direction of travel as seen on paper.
                    let n = -(b - a).norm().perp();
                    labels.push((along(a, b, n), 3.0, vector_label(label), blank));
                }
                regions.push(hit_band(&[a, b]));
            }
            _ => {}
        }
    }

    // Pass 3: marks and dimensions.
    for (i, (o, used)) in spec.objects.iter().zip(&uses).enumerate() {
        if o.is_hidden() {
            continue;
        }
        let at = |k: usize| pts[used[k]];
        let label = o.label.trim();
        let blank = !o.id.trim().is_empty() && is_blank(blanks, o.id.trim());
        let degenerate = |k: &[usize]| k.windows(2).any(|w| pts[w[0]].dist(pts[w[1]]) < 1e-6);
        match &o.shape {
            GeoShape::AngleMark { arcs, .. } => {
                let (v, u, w) = (at(0), at(1), at(2));
                if degenerate(&[used[0], used[1]]) || degenerate(&[used[0], used[2]]) {
                    return Err(failed(&object_ref(spec, i), Cf::Degenerate));
                }
                let angle = draw::sweep_between(u - v, w - v).abs();
                let r = if angle < 0.6 { 24.0 } else { 15.0 };
                // `arcs: 0` prints only the label (as the triangle kind does without its arc).
                if *arcs > 0 {
                    draw::angle_arcs(&mut svg, v, u, w, r, usize::from(*arcs));
                }
                if !label.is_empty() || blank {
                    let bis = draw::bisector_dir(v, u, w);
                    let reach = r + 3.0 * f64::from(arcs.saturating_sub(1)) + 3.0;
                    labels.push((vec![(v + bis * reach, bis)], 1.0, label.to_owned(), blank));
                }
            }
            GeoShape::RightAngle { .. } => {
                let (v, u, w) = (at(0), at(1), at(2));
                if degenerate(&[used[0], used[1]]) || degenerate(&[used[0], used[2]]) {
                    return Err(failed(&object_ref(spec, i), Cf::Degenerate));
                }
                draw::right_angle_mark(&mut svg, v, u - v, w - v, 10.0);
                block_mark(&mut placer, v + draw::bisector_dir(v, u, w) * 3.0);
                block_mark(&mut placer, v);
                if !label.is_empty() || blank {
                    let bis = draw::bisector_dir(v, u, w);
                    // Beyond the mark, like the triangle kind; a blank box needs more room between the arms.
                    let reach = if blank { 30.0 } else { 20.0 };
                    labels.push((vec![(v + bis * reach, bis)], 1.0, label.to_owned(), blank));
                }
            }
            GeoShape::EqualTicks { count, .. } => {
                draw::equal_ticks(&mut svg, at(0), at(1), usize::from(*count));
                block_mark(&mut placer, at(0).mid(at(1)));
            }
            GeoShape::ParallelMarks { count, .. } => {
                draw::parallel_marks(&mut svg, at(0), at(1), usize::from(*count));
                block_mark(&mut placer, at(0).mid(at(1)));
            }
            GeoShape::Dimension { kind, flip, .. } => {
                let (a, b) = (at(0), at(1));
                if a.dist(b) < 1e-6 {
                    return Err(failed(&object_ref(spec, i), Cf::Degenerate));
                }
                // Away from the figure, unless flipped.
                let n = (b - a).norm().perp();
                let mut side = if n.dot(a.mid(b) - centroid) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                if *flip {
                    side = -side;
                }
                let text = if blank { "" } else { label };
                let mut r = match kind {
                    DimensionKind::Arrow => draw::dimension_line(&mut svg, a, b, side * 14.0, text, LABEL),
                    DimensionKind::Brace => draw::brace(&mut svg, a, b, n * side, text, LABEL),
                };
                if blank && *kind == DimensionKind::Brace {
                    // Beyond the brace's tip (as `draw::brace` shapes it).
                    let h = (a.dist(b) * 0.08).clamp(4.0, 8.0);
                    let tip = a.mid(b) + n * side * (2.0 + 2.0 * h);
                    r = svg.blank_toward(tip, n * side, 3.0, label, LABEL);
                } else if blank {
                    // On the dimension line, with the line knocked out behind the box.
                    let ctr = p((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
                    let (bw, bh) = svg::blank_size(svg::blank_prefix(label), LABEL);
                    svg.knockout(&Rect {
                        x0: ctr.x - bw / 2.0 - 1.5,
                        y0: ctr.y - bh / 2.0 - 1.5,
                        x1: ctr.x + bw / 2.0 + 1.5,
                        y1: ctr.y + bh / 2.0 + 1.5,
                    });
                    r = svg.blank_at(ctr, svg::blank_prefix(label), LABEL);
                }
                placer.block(r);
            }
            GeoShape::Text { x, y } if !label.is_empty() => {
                let q = to(p(*x, *y));
                let r = svg.text_centered(q, label, LABEL);
                placer.block(r);
                regions.push(HitRegion {
                    id: format!("object:{i}"),
                    kind: HitKind::Object,
                    path: poly_path(&[p(r.x0, r.y0), p(r.x1, r.y0), p(r.x1, r.y1), p(r.x0, r.y1)]),
                });
            }
            _ => {}
        }
    }

    // Pass 4: dots, then point names (widest free direction), then object labels.
    // Where three or more strokes meet (diagonals crossing) a label would read as the point's name.
    for (i, dirs) in incident.iter().enumerate() {
        if dirs.len() >= 3 {
            block_mark(&mut placer, pts[i]);
        }
    }
    for (i, q) in spec.points.iter().enumerate() {
        if q.dot && visible[i] {
            svg.dot(pts[i], 2.2);
            placer.block(Rect {
                x0: pts[i].x - 3.0,
                y0: pts[i].y - 3.0,
                x1: pts[i].x + 3.0,
                y1: pts[i].y + 3.0,
            });
        }
    }
    for (i, q) in spec.points.iter().enumerate() {
        if !visible[i] {
            continue;
        }
        let id = q.id.trim();
        let name = q.label.as_deref().map_or(id, str::trim);
        let blank = is_blank(blanks, id);
        if name.is_empty() && !blank {
            continue;
        }
        let pref = if incident[i].is_empty() {
            away(pts[i])
        } else {
            P::polar(widest_gap(incident[i].clone(), away(pts[i]).angle()))
        };
        put_label(&mut svg, &mut placer, pts[i], pref, 4.0, name, blank);
    }
    for (c0, rr, text, blank) in &circle_labels {
        // Upper right first (the textbook habit), then round the circle.
        let anchors: Vec<(P, P)> = [-45.0f64, -135.0, 45.0, 135.0, -90.0, 0.0, 90.0, 180.0]
            .iter()
            .map(|a| {
                let d = P::polar(a.to_radians());
                (*c0 + d * *rr, d)
            })
            .collect();
        let stand_in = if *blank {
            blank_stand_in(text)
        } else {
            text.clone()
        };
        let ctr = placer.place_any(&anchors, 3.0, &stand_in, LABEL);
        if *blank {
            svg.blank_at(ctr, svg::blank_prefix(text), LABEL);
        } else {
            svg.text_centered(ctr, text, LABEL);
        }
    }
    for (anchors, gap, text, blank) in &labels {
        let Some(&(at, pref)) = anchors.first() else {
            continue;
        };
        if pref.len() < 1e-9 {
            if *blank {
                svg.blank_at(at, svg::blank_prefix(text), LABEL);
            } else {
                placer.block(svg.text_centered(at, text, LABEL));
            }
        } else if *blank {
            let ctr = placer.place_any(anchors, *gap, &blank_stand_in(text), LABEL);
            svg.blank_at(ctr, svg::blank_prefix(text), LABEL);
        } else {
            let ctr = placer.place_any(anchors, *gap, text, LABEL);
            svg.text_centered(ctr, text, LABEL);
        }
    }
    for (i, q) in pts.iter().enumerate() {
        if visible[i] {
            regions.push(HitRegion {
                id: format!("point:{}", spec.points[i].id.trim()),
                kind: HitKind::Point,
                path: circle_path(*q, 8.0),
            });
        }
    }

    if spec.schematic {
        let bottom = svg_bottom(&pts, &visible, &clip);
        svg.upright(|svg| {
            svg.text_centered(p(0.0, bottom + 22.0), SCHEMATIC_NOTE, SMALL);
        });
    }

    Ok(Drawn {
        svg,
        regions,
        frame,
        alt: alt(spec, &visible),
    })
}

/// The lowest drawn y (screen) of the figure, for the schematic note.
fn svg_bottom(pts: &[P], visible: &[bool], clip: &Rect) -> f64 {
    pts.iter()
        .zip(visible)
        .filter(|(_, v)| **v)
        .map(|(q, _)| q.y)
        .fold(clip.y1 - 18.0, f64::max)
}

/// A vector's name with arrows over it: each run of letters gets one (`a + b` → `\vec{a} + \vec{b}`, `AB` →
/// `\overrightarrow{AB}`). A label that already uses markup is kept as typed.
fn vector_label(label: &str) -> String {
    if label.contains('\\') {
        return label.to_owned();
    }
    let mut out = String::new();
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        match run.chars().count() {
            0 => {}
            1 => out.push_str(&format!("\\vec{{{run}}}")),
            _ => out.push_str(&format!("\\overrightarrow{{{run}}}")),
        }
        run.clear();
    };
    let mut chars = label.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_alphabetic() {
            run.push(ch);
        } else if (ch == '_' || ch == '^') && !run.is_empty() {
            // An index belongs to the name before it (`e_x` → e⃗ with index x): arrow on the base only.
            flush(&mut run, &mut out);
            out.push(ch);
            if chars.peek() == Some(&'{') {
                for c in chars.by_ref() {
                    out.push(c);
                    if c == '}' {
                        break;
                    }
                }
            } else if let Some(c) = chars.next() {
                out.push(c);
            }
        } else {
            flush(&mut run, &mut out);
            out.push(ch);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// A label waiting for placement: candidate anchors `(at, preferred direction)`, gap, text, blank.
type PendingLabel = (Vec<(P, P)>, f64, String, bool);

/// Label anchors along a segment: the middle first, then a third of the way from either end, on side `n` first.
fn along(a: P, b: P, n: P) -> Vec<(P, P)> {
    [0.5, 0.32, 0.68]
        .iter()
        .map(|&t| (a.lerp(b, t), n))
        .chain([(a.mid(b), -n)])
        .collect()
}

/// Keeps labels off a tick or parallel mark drawn at `m`.
fn block_mark(placer: &mut LabelPlacer, m: P) {
    placer.block(Rect {
        x0: m.x - 6.0,
        y0: m.y - 6.0,
        x1: m.x + 6.0,
        y1: m.y + 6.0,
    });
}

/// A label (or the student's blank) next to `at`, placed by the collision-avoiding placer.
fn put_label(svg: &mut Svg, placer: &mut LabelPlacer, at: P, pref: P, gap: f64, text: &str, blank: bool) {
    if blank {
        let ctr = placer.place(at, pref, gap, &blank_stand_in(text), LABEL);
        svg.blank_at(ctr, svg::blank_prefix(text), LABEL);
    } else {
        let ctr = placer.place(at, pref, gap, text, LABEL);
        svg.text_centered(ctr, text, LABEL);
    }
}

/// Text of about the width of a blank for `label`, so the placer reserves the right room.
fn blank_stand_in(label: &str) -> String {
    let (bw, _) = svg::blank_size(svg::blank_prefix(label), LABEL);
    "0".repeat(((bw / (LABEL * 0.5)).ceil() as usize).max(1))
}

fn alt(spec: &GeometrySpec, visible: &[bool]) -> String {
    let names: Vec<String> = spec
        .points
        .iter()
        .zip(visible)
        .filter(|(q, v)| **v && q.label.as_deref().is_none_or(|l| !l.trim().is_empty()))
        .map(|(q, _)| svg::plain(q.label.as_deref().unwrap_or(&q.id).trim()))
        .collect();
    let mut count: Vec<(&str, usize)> = Vec::new();
    for o in spec.objects.iter().filter(|o| !o.is_hidden()) {
        let noun = match o.shape {
            GeoShape::Segment { .. } => "szakasz",
            GeoShape::Ray { .. } => "félegyenes",
            GeoShape::Line { .. } => "egyenes",
            GeoShape::Polygon { .. } => "sokszög",
            GeoShape::Circle { .. } => "kör",
            GeoShape::Arc { .. } => "körív",
            GeoShape::Sector { .. } => "körcikk",
            GeoShape::Vector { .. } => "vektor",
            GeoShape::AngleMark { .. } => "szögjelölés",
            GeoShape::RightAngle { .. } => "derékszög-jelölés",
            _ => continue,
        };
        match count.iter_mut().find(|(n, _)| *n == noun) {
            Some(e) => e.1 += 1,
            None => count.push((noun, 1)),
        }
    }
    let mut s = String::from("Geometriai ábra");
    if !names.is_empty() {
        s.push_str(&format!(": {} pont", names.join(", ")));
    }
    if !count.is_empty() {
        let parts: Vec<String> = count.iter().map(|(n, k)| format!("{k} {n}")).collect();
        s.push_str(&format!("; {}", parts.join(", ")));
    }
    s.push('.');
    if spec.schematic {
        s.push(' ');
        s.push_str(SCHEMATIC_NOTE);
    }
    s
}

pub fn render(spec: &GeometrySpec, opts: &RenderOpts) -> Result<RenderedDiagram, DiagramError> {
    let d = draw(spec, opts)?;
    let (svg, width, height) = d.svg.finish(6.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu: d.alt,
    })
}

pub fn hit_regions(spec: &GeometrySpec, opts: &RenderOpts) -> Vec<HitRegion> {
    draw(spec, opts).map(|d| d.regions).unwrap_or_default()
}

pub fn frame(spec: &GeometrySpec, opts: &RenderOpts) -> Option<GeometryFrame> {
    draw(spec, opts).ok().map(|d| d.frame)
}
