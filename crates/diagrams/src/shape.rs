//! C. Négyszögek és térbeli testek (cavalier projection, hidden edges dashed).

use crate::draw::{Fill, altitude, angle_arc, bisector_dir, fill_region, right_angle_mark};
use crate::geom::{P, Rect, p};
use crate::num::{c, fnv};
use crate::svg::{HIDDEN, LABEL, MAIN, Stroke, Svg, THIN, plain};
use crate::{DiagramError, RenderedDiagram, SectionKind, ShapeKind, ShapeSpec};

const FIT_W: f64 = 300.0;
const FIT_H: f64 = 230.0;
/// Cavalier depth factor: depth drawn at 45° with half length.
const K: f64 = 0.353_553_390_6;
const VERTEX_SIZE: f64 = 15.0;
const NAMES: [&str; 16] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P",
];

fn positive(vals: &[f64]) -> Result<(), DiagramError> {
    if vals.iter().all(|v| v.is_finite() && *v > 0.0) {
        Ok(())
    } else {
        Err(DiagramError::InvalidDimension)
    }
}

fn angle_ok(deg: f64) -> Result<(), DiagramError> {
    if deg.is_finite() && deg > 0.0 && deg < 180.0 {
        Ok(())
    } else {
        Err(DiagramError::InvalidDimension)
    }
}

fn label<'a>(spec: &'a ShapeSpec, key: &str) -> Option<&'a str> {
    spec.labels.get(key).map(|s| s.trim()).filter(|s| !s.is_empty())
}

pub fn shape_name(k: ShapeKind) -> &'static str {
    match k {
        ShapeKind::Parallelogram => "Paralelogramma",
        ShapeKind::Trapezoid => "Trapéz",
        ShapeKind::Rhombus => "Rombusz",
        ShapeKind::Kite => "Deltoid",
        ShapeKind::Rectangle => "Téglalap",
        ShapeKind::Cube => "Kocka",
        ShapeKind::Cuboid => "Téglatest",
        ShapeKind::Cylinder => "Henger",
        ShapeKind::Pyramid => "Négyzet alapú gúla",
        ShapeKind::Cone => "Kúp",
        ShapeKind::Sphere => "Gömb",
        ShapeKind::Prism => "Szabályos hasáb",
        ShapeKind::RegularPyramid => "Szabályos gúla",
        ShapeKind::Tetrahedron => "Szabályos tetraéder",
        ShapeKind::CornerTetrahedron => "Sarokgúla (három derékszöggel)",
        ShapeKind::TruncatedCone => "Csonka kúp",
        ShapeKind::TruncatedPyramid => "Csonka gúla",
        ShapeKind::Hemisphere => "Félgömb",
    }
}

/// Fits model points into the target box; returns the transform `(scale, offset)`.
fn fit(pts: &[P]) -> impl Fn(P) -> P + use<> {
    let mut r = Rect::empty();
    for q in pts {
        r.include(*q);
    }
    let s = (FIT_W / r.w().max(1e-9)).min(FIT_H / r.h().max(1e-9));
    move |q: P| p((q.x - r.x0) * s, (q.y - r.y0) * s)
}

fn centroid(pts: &[P]) -> P {
    pts.iter().fold(p(0.0, 0.0), |acc, q| acc + *q) * (1.0 / pts.len().max(1) as f64)
}

/// Label beside segment `a`–`b`, on the side away from `inside`.
fn edge_label(svg: &mut Svg, a: P, b: P, inside: P, text: &str) {
    let m = a.mid(b);
    let n = (b - a).perp().norm();
    let n = if n.dot(inside - m) > 0.0 { -n } else { n };
    svg.label_toward(m, n, 4.0, text, LABEL);
}

/// Label beside segment `a`–`b` on the side given by `dir` (projected onto the segment normal).
fn edge_label_dir(svg: &mut Svg, a: P, b: P, dir: P, text: &str) {
    let m = a.mid(b);
    let n = (b - a).perp().norm();
    let n = if n.dot(dir) < 0.0 { -n } else { n };
    svg.label_toward(m, n, 4.0, text, LABEL);
}

fn vertex_labels(svg: &mut Svg, v: &[P], ctr: P, count: usize) {
    for (i, q) in v.iter().take(count).enumerate() {
        svg.label_toward(*q, (*q - ctr).norm(), 3.0, NAMES[i], VERTEX_SIZE);
    }
}

// ------------------------------------------------------------------ 2D

/// The quadrilateral's vertices A, B, C, D in model units (y down), before fitting.
pub(crate) fn quad_model(spec: &ShapeSpec) -> Result<[P; 4], DiagramError> {
    let (a, b) = (spec.a, spec.b);
    Ok(match spec.shape {
        ShapeKind::Rectangle => {
            positive(&[a, b])?;
            [p(0.0, 0.0), p(a, 0.0), p(a, -b), p(0.0, -b)]
        }
        ShapeKind::Parallelogram | ShapeKind::Rhombus => {
            let side = if spec.shape == ShapeKind::Rhombus { a } else { b };
            positive(&[a, side])?;
            angle_ok(spec.angle_deg)?;
            let t = spec.angle_deg.to_radians();
            let d = p(side * t.cos(), -side * t.sin());
            [p(0.0, 0.0), p(a, 0.0), p(a, 0.0) + d, d]
        }
        ShapeKind::Trapezoid => {
            positive(&[a, spec.c, spec.h])?;
            let off = (a - spec.c) / 2.0;
            [p(0.0, 0.0), p(a, 0.0), p(off + spec.c, -spec.h), p(off, -spec.h)]
        }
        _ => {
            // Kite: symmetry axis AC = d1 (= a) vertical, BD = d2 (= b) crossing it at 70 % of the height.
            positive(&[a, b])?;
            [
                p(0.0, 0.0),
                p(b / 2.0, -0.7 * a),
                p(0.0, -a),
                p(-b / 2.0, -0.7 * a),
            ]
        }
    })
}

fn quad(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    let model = quad_model(spec)?;
    let tf = fit(&model);
    let v = model.map(&tf);
    let ctr = centroid(&v);
    let diag = |svg: &mut Svg, i: usize, j: usize, key: &str, toward: usize, always: bool| {
        let text = label(spec, key);
        if text.is_none() && !always {
            return;
        }
        svg.line(v[i], v[j], &THIN);
        if let Some(t) = text {
            let at = v[i].lerp(v[j], 0.3);
            let n = (v[j] - v[i]).perp().norm();
            let n = if n.dot(v[toward] - at) < 0.0 { -n } else { n };
            svg.label_toward(at, n, 3.0, t, LABEL);
        }
    };
    match spec.shape {
        ShapeKind::Kite => {
            diag(svg, 0, 2, "a", 1, true);
            diag(svg, 1, 3, "b", 2, true);
            let m = p(v[0].x, v[1].y);
            right_angle_mark(svg, m, v[1] - m, v[2] - m, 9.0);
        }
        ShapeKind::Rhombus => {
            if label(spec, "d").is_some() {
                diag(svg, 0, 2, "d", 1, false);
                svg.line(v[1], v[3], &THIN);
            }
        }
        _ => diag(svg, 0, 2, "d", 1, false),
    }
    svg.polygon(&v, &MAIN, "none");
    if spec.show_height && spec.shape != ShapeKind::Rectangle && spec.shape != ShapeKind::Kite {
        altitude(svg, v[3], v[0], v[1], label(spec, "m").unwrap_or(""), LABEL);
    }
    let sides: &[(usize, &str)] = match spec.shape {
        ShapeKind::Rectangle | ShapeKind::Parallelogram => &[(0, "a"), (1, "b")],
        ShapeKind::Trapezoid => &[(0, "a"), (1, "b"), (2, "c")],
        ShapeKind::Rhombus => &[(0, "a")],
        _ => &[(0, "s")],
    };
    for &(e, key) in sides {
        if let Some(t) = label(spec, key) {
            edge_label(svg, v[e], v[(e + 1) % 4], ctr, t);
        }
    }
    if spec.vertex_labels {
        vertex_labels(svg, &v, ctr, 4);
    }
    Ok(())
}

// ------------------------------------------------------------------ polyhedra

type V3 = [f64; 3];

fn proj(q: V3) -> P {
    p(q[0] + K * q[2], -(q[1] + K * q[2]))
}

fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Draws a convex polyhedron: an edge is visible when one of its faces faces the viewer.
fn polyhedron(svg: &mut Svg, verts: &[V3], faces: &[&[usize]], v2: &[P]) -> Vec<(usize, usize)> {
    let n = verts.len() as f64;
    let ctr = verts.iter().fold([0.0; 3], |acc, q| {
        [acc[0] + q[0] / n, acc[1] + q[1] / n, acc[2] + q[2] / n]
    });
    let sight = [-K, -K, 1.0];
    let mut edges: Vec<(usize, usize, bool)> = Vec::new();
    for f in faces {
        let mut nrm = cross3(sub3(verts[f[1]], verts[f[0]]), sub3(verts[f[2]], verts[f[0]]));
        if dot3(nrm, sub3(verts[f[0]], ctr)) < 0.0 {
            nrm = [-nrm[0], -nrm[1], -nrm[2]];
        }
        let visible = dot3(nrm, sight) < -1e-9;
        for k in 0..f.len() {
            let (i, j) = (f[k], f[(k + 1) % f.len()]);
            let key = (i.min(j), i.max(j));
            match edges.iter_mut().find(|e| (e.0, e.1) == key) {
                Some(e) => e.2 |= visible,
                None => edges.push((key.0, key.1, visible)),
            }
        }
    }
    for &(i, j, _) in edges.iter().filter(|e| !e.2) {
        svg.line(v2[i], v2[j], &HIDDEN);
    }
    for &(i, j, _) in edges.iter().filter(|e| e.2) {
        svg.line(v2[i], v2[j], &MAIN);
    }
    edges.into_iter().map(|(i, j, _)| (i, j)).collect()
}

/// Direction in the middle of the widest angular gap between the edges meeting at vertex `i`.
fn free_direction(v: &[P], edges: &[(usize, usize)], i: usize) -> P {
    let mut angles: Vec<f64> = edges
        .iter()
        .filter_map(|&(a, b)| {
            if a == i {
                Some(b)
            } else if b == i {
                Some(a)
            } else {
                None
            }
        })
        .map(|j| (v[j] - v[i]).angle())
        .collect();
    if angles.is_empty() {
        return p(0.0, -1.0);
    }
    angles.sort_by(f64::total_cmp);
    let mut best = (0.0, 0.0);
    for k in 0..angles.len() {
        let a0 = angles[k];
        let a1 = if k + 1 < angles.len() {
            angles[k + 1]
        } else {
            angles[0] + std::f64::consts::TAU
        };
        if a1 - a0 > best.0 + 1e-9 {
            best = (a1 - a0, (a0 + a1) / 2.0);
        }
    }
    P::polar(best.1)
}

fn solid_vertex_labels(svg: &mut Svg, v: &[P], edges: &[(usize, usize)], count: usize) {
    for (i, q) in v.iter().take(count).enumerate() {
        svg.label_toward(*q, free_direction(v, edges, i), 3.0, NAMES[i], VERTEX_SIZE);
    }
}

fn box_solid(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    let (a, b, h) = if spec.shape == ShapeKind::Cube {
        positive(&[spec.a])?;
        (spec.a, spec.a, spec.a)
    } else {
        positive(&[spec.a, spec.b, spec.c])?;
        (spec.a, spec.b, spec.c)
    };
    let verts: Vec<V3> = vec![
        [0.0, 0.0, 0.0],
        [a, 0.0, 0.0],
        [a, 0.0, b],
        [0.0, 0.0, b],
        [0.0, h, 0.0],
        [a, h, 0.0],
        [a, h, b],
        [0.0, h, b],
    ];
    let model: Vec<P> = verts.iter().map(|q| proj(*q)).collect();
    let tf = fit(&model);
    let v: Vec<P> = model.into_iter().map(&tf).collect();
    let faces: [&[usize]; 6] = [
        &[0, 1, 2, 3],
        &[4, 5, 6, 7],
        &[0, 1, 5, 4],
        &[3, 2, 6, 7],
        &[0, 3, 7, 4],
        &[1, 2, 6, 5],
    ];
    let edges = polyhedron(svg, &verts, &faces, &v);
    box_extras(spec, svg, &v, (a, b, h), &tf);
    if let Some(t) = label(spec, "a") {
        edge_label_dir(svg, v[0], v[1], p(0.0, 1.0), t);
    }
    if spec.shape == ShapeKind::Cuboid {
        if let Some(t) = label(spec, "b") {
            edge_label_dir(svg, v[1], v[2], p(1.0, 1.0), t);
        }
        if let Some(t) = label(spec, "c") {
            edge_label_dir(svg, v[0], v[4], p(-1.0, 0.0), t);
        }
    }
    if spec.vertex_labels {
        solid_vertex_labels(svg, &v, &edges, 8);
    }
    Ok(())
}

fn pyramid(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    positive(&[spec.a, spec.h])?;
    let (a, h) = (spec.a, spec.h);
    let verts: Vec<V3> = vec![
        [0.0, 0.0, 0.0],
        [a, 0.0, 0.0],
        [a, 0.0, a],
        [0.0, 0.0, a],
        [a / 2.0, h, a / 2.0],
    ];
    let foot3 = [a / 2.0, 0.0, a / 2.0];
    let mut model: Vec<P> = verts.iter().map(|q| proj(*q)).collect();
    model.push(proj(foot3));
    let tf = fit(&model);
    let v: Vec<P> = model.into_iter().map(&tf).collect();
    let faces: [&[usize]; 5] = [&[0, 1, 2, 3], &[0, 1, 4], &[1, 2, 4], &[2, 3, 4], &[3, 0, 4]];
    let edges = polyhedron(svg, &verts, &faces, &v[..5]);
    let t = v[5];
    if spec.show_height {
        svg.line(v[4], t, &HIDDEN);
        svg.dot(t, 1.8);
        if let Some(m) = label(spec, "m") {
            svg.label_toward(v[4].lerp(t, 0.55), p(-1.0, 0.0), 3.0, m, LABEL);
        }
    }
    if let Some(s) = label(spec, "a") {
        edge_label_dir(svg, v[0], v[1], p(0.0, 1.0), s);
    }
    if let Some(s) = label(spec, "s") {
        edge_label_dir(svg, v[2], v[4], p(1.0, 0.0), s);
    }
    if spec.vertex_labels {
        solid_vertex_labels(svg, &v[..5], &edges, 5);
    }
    Ok(())
}

/// Space and face diagonals, the angle between them, the inscribed sphere and plane sections of a cube or cuboid.
/// `v` are the eight projected corners; with no option set (and no `d` label) nothing is drawn.
fn box_extras(spec: &ShapeSpec, svg: &mut Svg, v: &[P], dims: (f64, f64, f64), tf: &impl Fn(P) -> P) {
    let (a, b, h) = dims;
    // Section first, so that the diagonals and labels stay on top of the hatching.
    if let Some(kind) = spec.section {
        let m = |i: usize, j: usize| v[i].mid(v[j]);
        let poly: Vec<P> = match kind {
            SectionKind::Diagonal => vec![v[0], v[2], v[6], v[4]],
            SectionKind::Midpoints => vec![m(4, 5), m(4, 7), m(4, 0)],
        };
        let mut ext = Rect::empty();
        let mut d = String::new();
        for (k, q) in poly.iter().enumerate() {
            ext.include(*q);
            d.push_str(&format!(
                "{}{},{} ",
                if k == 0 { 'M' } else { 'L' },
                c(q.x),
                c(q.y)
            ));
        }
        d.push('Z');
        let id = format!("hms{:08x}", fnv(&serde_json::to_string(spec).unwrap_or_default()));
        fill_region(svg, &id, &d, &ext, Fill::Diagonal);
        match kind {
            SectionKind::Diagonal => {
                svg.line(v[4], v[6], &MAIN);
                svg.line(v[0], v[2], &HIDDEN);
                svg.line(v[0], v[4], &MAIN);
                svg.line(v[2], v[6], &MAIN);
            }
            SectionKind::Midpoints => svg.polygon(&poly, &MAIN, "none"),
        }
    }
    if spec.inscribed_sphere && spec.shape == ShapeKind::Cube {
        let s = tf(p(1.0, 0.0)).x - tf(p(0.0, 0.0)).x;
        let ctr = tf(proj([a / 2.0, h / 2.0, b / 2.0]));
        svg.circle(ctr, a / 2.0 * s, &THIN, "none");
        svg.dot(ctr, 1.8);
    }
    let d_text = label(spec, "d");
    if d_text.is_some() || spec.space_diagonal || spec.diagonal_angle {
        svg.line(v[0], v[6], &HIDDEN);
        if let Some(t) = d_text {
            let at = v[0].lerp(v[6], 0.6);
            let n = (v[6] - v[0]).perp().norm();
            let n = if n.y > 0.0 { -n } else { n };
            svg.label_toward(at, n, 3.0, t, LABEL);
        }
    }
    if spec.face_diagonal || spec.diagonal_angle {
        svg.line(v[0], v[2], &HIDDEN);
        if let Some(t) = label(spec, "t") {
            svg.label_toward(v[0].lerp(v[2], 0.55), p(0.0, 1.0), 3.0, t, LABEL);
        }
    }
    if spec.diagonal_angle {
        angle_arc(svg, v[0], v[2], v[6], 30.0);
        let bis = bisector_dir(v[0], v[2], v[6]);
        let t = label(spec, "w").unwrap_or("α");
        svg.label_toward(v[0] + bis * 30.0, bis, 4.0, t, LABEL);
    }
}

// ------------------------------------------------------------------ A.6 prisms, pyramids, frusta

fn side_count(spec: &ShapeSpec) -> Result<usize, DiagramError> {
    let n = if spec.n == 0 { 3 } else { usize::from(spec.n) };
    if (3..=8).contains(&n) {
        Ok(n)
    } else {
        Err(DiagramError::InvalidDimension)
    }
}

/// Regular n-gon of edge `side` at height `y`; vertex 0 is front-left, vertex 1 front-right, then counter-clockwise.
fn ring(n: usize, side: f64, y: f64) -> Vec<V3> {
    let r = side / (2.0 * (std::f64::consts::PI / n as f64).sin());
    (0..n)
        .map(|k| {
            let phi = -std::f64::consts::FRAC_PI_2 + (2.0 * k as f64 - 1.0) * std::f64::consts::PI / n as f64;
            [r * phi.cos(), y, r * phi.sin()]
        })
        .collect()
}

/// A drawn convex solid: 3D vertices, projected fitted points (extras last) and the edges.
struct Solid {
    verts: Vec<V3>,
    v: Vec<P>,
    edges: Vec<(usize, usize)>,
}

fn build_solid(svg: &mut Svg, verts: Vec<V3>, faces: &[&[usize]], extra: &[V3]) -> Solid {
    let mut model: Vec<P> = verts.iter().map(|q| proj(*q)).collect();
    model.extend(extra.iter().map(|q| proj(*q)));
    let tf = fit(&model);
    let v: Vec<P> = model.into_iter().map(&tf).collect();
    let edges = polyhedron(svg, &verts, faces, &v[..verts.len()]);
    Solid { verts, v, edges }
}

/// Prism, regular pyramid, tetrahedron and truncated pyramid: one base ring and a top ring or an apex.
fn ring_solid(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    let kind = spec.shape;
    let n = match kind {
        ShapeKind::Tetrahedron => 3,
        ShapeKind::TruncatedPyramid => 4,
        _ => side_count(spec)?,
    };
    let height = if kind == ShapeKind::Tetrahedron {
        positive(&[spec.a])?;
        spec.a * (2.0_f64 / 3.0).sqrt()
    } else {
        positive(&[spec.a, spec.h])?;
        spec.h
    };
    let mut verts = ring(n, spec.a, 0.0);
    let mut faces: Vec<Vec<usize>> = vec![(0..n).collect()];
    let pointed = !matches!(kind, ShapeKind::Prism | ShapeKind::TruncatedPyramid);
    if pointed {
        verts.push([0.0, height, 0.0]);
        for k in 0..n {
            faces.push(vec![k, (k + 1) % n, n]);
        }
    } else {
        let top = if kind == ShapeKind::Prism {
            spec.a
        } else {
            if !(spec.a2.is_finite() && spec.a2 > 0.0 && spec.a2 < spec.a) {
                return Err(DiagramError::InvalidDimension);
            }
            spec.a2
        };
        verts.extend(ring(n, top, height));
        faces.push((n..2 * n).collect());
        for k in 0..n {
            let k1 = (k + 1) % n;
            faces.push(vec![k, k1, n + k1, n + k]);
        }
    }
    let face_refs: Vec<&[usize]> = faces.iter().map(Vec::as_slice).collect();
    let extra: Vec<V3> = if pointed { vec![[0.0, 0.0, 0.0]] } else { vec![] };
    let sol = build_solid(svg, verts, &face_refs, &extra);
    let v = &sol.v;
    if spec.show_height {
        let (top, base) = if pointed {
            (v[n], v[sol.verts.len()])
        } else {
            (centroid(&v[n..2 * n]), centroid(&v[..n]))
        };
        svg.line(top, base, &HIDDEN);
        svg.dot(base, 1.8);
        if let Some(m) = label(spec, "m") {
            svg.label_toward(top.lerp(base, 0.55), p(-1.0, 0.0), 3.0, m, LABEL);
        }
    } else if !pointed && let Some(m) = label(spec, "m") {
        edge_label_dir(svg, v[0], v[n], p(-1.0, 0.0), m);
    }
    if let Some(t) = label(spec, "a") {
        edge_label_dir(svg, v[0], v[1], p(0.0, 1.0), t);
    }
    if kind == ShapeKind::TruncatedPyramid
        && let Some(t) = label(spec, "b")
    {
        edge_label_dir(svg, v[n], v[n + 1], p(0.0, -1.0), t);
    }
    if let Some(t) = label(spec, "s") {
        edge_label_dir(svg, v[1], v[if pointed { n } else { n + 1 }], p(1.0, 0.0), t);
    }
    if spec.vertex_labels {
        solid_vertex_labels(svg, &sol.v, &sol.edges, sol.verts.len());
    }
    Ok(())
}

fn corner_tetrahedron(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    positive(&[spec.a, spec.b, spec.c])?;
    let (a, b, c3) = (spec.a, spec.b, spec.c);
    let verts: Vec<V3> = vec![[0.0, 0.0, 0.0], [a, 0.0, 0.0], [0.0, 0.0, b], [0.0, c3, 0.0]];
    let faces: [&[usize]; 4] = [&[0, 1, 2], &[0, 1, 3], &[0, 2, 3], &[1, 2, 3]];
    let sol = build_solid(svg, verts, &faces, &[]);
    let v = &sol.v;
    for (i, j) in [(1, 3), (3, 2), (1, 2)] {
        right_angle_mark(svg, v[0], v[i] - v[0], v[j] - v[0], 8.0);
    }
    if let Some(t) = label(spec, "a") {
        edge_label_dir(svg, v[0], v[1], p(0.0, 1.0), t);
    }
    if let Some(t) = label(spec, "b") {
        edge_label_dir(svg, v[0], v[2], p(-1.0, 1.0), t);
    }
    if let Some(t) = label(spec, "c") {
        edge_label_dir(svg, v[0], v[3], p(-1.0, 0.0), t);
    }
    if spec.vertex_labels {
        solid_vertex_labels(svg, &sol.v, &sol.edges, 4);
    }
    Ok(())
}

// ------------------------------------------------------------------ round solids

/// Half ellipse arc (screen): front = lower half (through `+ry`), back = upper half.
fn half_ellipse(ctr: P, rx: f64, ry: f64, front: bool) -> (String, Vec<P>) {
    let (from, to) = if front {
        (ctr - p(rx, 0.0), ctr + p(rx, 0.0))
    } else {
        (ctr + p(rx, 0.0), ctr - p(rx, 0.0))
    };
    let d = format!(
        "M{},{} A{},{} 0 0 0 {},{}",
        c(from.x),
        c(from.y),
        c(rx),
        c(ry),
        c(to.x),
        c(to.y)
    );
    let ext = if front {
        vec![from, to, ctr + p(0.0, ry)]
    } else {
        vec![from, to, ctr - p(0.0, ry)]
    };
    (d, ext)
}

fn round_solid(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    let r = spec.r;
    match spec.shape {
        ShapeKind::Cylinder => {
            positive(&[r, spec.h])?;
            let s = (FIT_W * 0.8 / (2.0 * r)).min(FIT_H / (spec.h + 0.6 * r));
            let (rx, hh) = (r * s, spec.h * s);
            let ry = 0.3 * rx;
            let bot = p(0.0, 0.0);
            let top = p(0.0, -hh);
            let (d, e) = half_ellipse(bot, rx, ry, false);
            svg.path(&d, &e, &HIDDEN, "none");
            let (d, e) = half_ellipse(bot, rx, ry, true);
            svg.path(&d, &e, &MAIN, "none");
            svg.ellipse(top, rx, ry, &MAIN, "none");
            svg.line(p(-rx, 0.0), p(-rx, -hh), &MAIN);
            svg.line(p(rx, 0.0), p(rx, -hh), &MAIN);
            if spec.show_height {
                svg.line(bot, top, &HIDDEN);
                svg.dot(bot, 1.8);
                if let Some(m) = label(spec, "m") {
                    svg.label_toward(bot.mid(top), p(1.0, 0.0), 3.0, m, LABEL);
                }
            }
            if spec.show_radius {
                svg.line(top, top + p(rx, 0.0), &THIN);
                svg.dot(top, 1.8);
                if let Some(t) = label(spec, "r") {
                    svg.label_toward(top + p(rx / 2.0, 0.0), p(0.0, -1.0), 2.0, t, LABEL);
                }
            }
        }
        ShapeKind::Cone => {
            positive(&[r, spec.h])?;
            let s = (FIT_W * 0.8 / (2.0 * r)).min(FIT_H / (spec.h + 0.3 * r));
            let (rx, hh) = (r * s, spec.h * s);
            let ry = 0.3 * rx;
            let apex = p(0.0, -hh);
            // Tangent points of the silhouette lines on the base ellipse.
            let (tx, ty) = if hh > ry * 1.05 {
                (rx * (1.0 - (ry / hh).powi(2)).sqrt(), -ry * ry / hh)
            } else {
                (rx, 0.0)
            };
            let back = format!(
                "M{},{} A{},{} 0 0 0 {},{}",
                c(tx),
                c(ty),
                c(rx),
                c(ry),
                c(-tx),
                c(ty)
            );
            svg.path(&back, &[p(tx, ty), p(-tx, ty), p(0.0, -ry)], &HIDDEN, "none");
            let front = format!(
                "M{},{} A{},{} 0 1 0 {},{}",
                c(-tx),
                c(ty),
                c(rx),
                c(ry),
                c(tx),
                c(ty)
            );
            svg.path(&front, &[p(-rx, 0.0), p(rx, 0.0), p(0.0, ry)], &MAIN, "none");
            svg.line(apex, p(-tx, ty), &MAIN);
            svg.line(apex, p(tx, ty), &MAIN);
            if spec.show_height {
                svg.line(apex, p(0.0, 0.0), &HIDDEN);
                if let Some(m) = label(spec, "m") {
                    svg.label_toward(apex.lerp(p(0.0, 0.0), 0.55), p(-1.0, 0.0), 3.0, m, LABEL);
                }
            }
            if spec.show_radius {
                svg.line(p(0.0, 0.0), p(rx, 0.0), &HIDDEN);
                if let Some(t) = label(spec, "r") {
                    svg.label_toward(p(rx / 2.0, 0.0), p(0.0, 1.0), 2.0, t, LABEL);
                }
            }
            if spec.show_height || spec.show_radius {
                svg.dot(p(0.0, 0.0), 1.8);
            }
            if let Some(t) = label(spec, "s") {
                edge_label_dir(svg, apex, p(tx, ty), p(1.0, 0.0), t);
            }
            if spec.inscribed_sphere {
                let rho_px = r * spec.h / (r + r.hypot(spec.h)) * rx / r;
                svg.circle(p(0.0, -rho_px), rho_px, &THIN, "none");
                svg.dot(p(0.0, -rho_px), 1.8);
            }
            if spec.vertex_labels {
                svg.label_toward(apex, p(0.0, -1.0), 3.0, "M", VERTEX_SIZE);
            }
        }
        _ => {
            positive(&[r])?;
            let rr = (FIT_H * 0.9) / 2.0;
            let ry = 0.28 * rr;
            let o = p(0.0, 0.0);
            svg.circle(o, rr, &MAIN, "none");
            let (d, e) = half_ellipse(o, rr, ry, false);
            svg.path(&d, &e, &HIDDEN, "none");
            let (d, e) = half_ellipse(o, rr, ry, true);
            svg.path(&d, &e, &Stroke::solid(1.2), "none");
            svg.dot(o, 2.0);
            if spec.show_radius {
                svg.line(o, p(rr, 0.0), &THIN);
                if let Some(t) = label(spec, "r") {
                    svg.label_toward(p(rr / 2.0, 0.0), p(0.0, -1.0), 2.0, t, LABEL);
                }
            }
            if spec.vertex_labels {
                svg.label_toward(o, p(-1.0, 1.0), 3.0, "O", VERTEX_SIZE);
            }
        }
    }
    Ok(())
}

fn truncated_cone(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    let (r, r2, h) = (spec.r, spec.r2, spec.h);
    positive(&[r, r2, h])?;
    if r2 >= r {
        return Err(DiagramError::InvalidDimension);
    }
    let s = (FIT_W * 0.8 / (2.0 * r)).min(FIT_H / (h + 0.3 * r + 0.3 * r2));
    let (rx, rx2, hh) = (r * s, r2 * s, h * s);
    let (ry, ry2) = (0.3 * rx, 0.3 * rx2);
    let k = r2 / r;
    let full = hh / (1.0 - k);
    let (tx, ty) = if full > ry * 1.05 {
        (rx * (1.0 - (ry / full).powi(2)).sqrt(), -ry * ry / full)
    } else {
        (rx, 0.0)
    };
    let (ux, uy) = (tx * k, -hh + ty * k);
    let back = format!(
        "M{},{} A{},{} 0 0 0 {},{}",
        c(tx),
        c(ty),
        c(rx),
        c(ry),
        c(-tx),
        c(ty)
    );
    svg.path(&back, &[p(tx, ty), p(-tx, ty), p(0.0, -ry)], &HIDDEN, "none");
    let front = format!(
        "M{},{} A{},{} 0 1 0 {},{}",
        c(-tx),
        c(ty),
        c(rx),
        c(ry),
        c(tx),
        c(ty)
    );
    svg.path(&front, &[p(-rx, 0.0), p(rx, 0.0), p(0.0, ry)], &MAIN, "none");
    let top = p(0.0, -hh);
    svg.ellipse(top, rx2, ry2, &MAIN, "none");
    svg.line(p(-tx, ty), p(-ux, uy), &MAIN);
    svg.line(p(tx, ty), p(ux, uy), &MAIN);
    let bot = p(0.0, 0.0);
    if spec.show_height {
        svg.line(top, bot, &HIDDEN);
        if let Some(m) = label(spec, "m") {
            svg.label_toward(top.lerp(bot, 0.55), p(-1.0, 0.0), 3.0, m, LABEL);
        }
    }
    if spec.show_radius {
        svg.line(bot, p(rx, 0.0), &HIDDEN);
        if let Some(t) = label(spec, "r") {
            svg.label_toward(p(rx / 2.0, 0.0), p(0.0, 1.0), 2.0, t, LABEL);
        }
        svg.line(top, top + p(rx2, 0.0), &THIN);
        if let Some(t) = label(spec, "b") {
            svg.label_toward(top + p(rx2 / 2.0, 0.0), p(0.0, -1.0), 2.0, t, LABEL);
        }
    }
    if spec.show_height || spec.show_radius {
        svg.dot(bot, 1.8);
        svg.dot(top, 1.8);
    }
    if let Some(t) = label(spec, "s") {
        edge_label_dir(svg, p(tx, ty), p(ux, uy), p(1.0, 0.0), t);
    }
    Ok(())
}

fn hemisphere(spec: &ShapeSpec, svg: &mut Svg) -> Result<(), DiagramError> {
    positive(&[spec.r])?;
    let rr = (FIT_H * 0.8).min(FIT_W / 2.0);
    let ry = 0.28 * rr;
    let o = p(0.0, 0.0);
    let dome = format!("M{},0 A{},{} 0 0 1 {},0", c(-rr), c(rr), c(rr), c(rr));
    svg.path(&dome, &[p(-rr, 0.0), p(rr, 0.0), p(0.0, -rr)], &MAIN, "none");
    let (d, e) = half_ellipse(o, rr, ry, false);
    svg.path(&d, &e, &HIDDEN, "none");
    let (d, e) = half_ellipse(o, rr, ry, true);
    svg.path(&d, &e, &MAIN, "none");
    svg.dot(o, 2.0);
    if spec.show_radius {
        svg.line(o, p(rr, 0.0), &THIN);
        if let Some(t) = label(spec, "r") {
            svg.label_toward(p(rr / 2.0, 0.0), p(0.0, -1.0), 2.0, t, LABEL);
        }
    }
    if spec.show_height {
        svg.line(o, p(0.0, -rr), &HIDDEN);
        if let Some(m) = label(spec, "m") {
            svg.label_toward(p(0.0, -rr / 2.0), p(-1.0, 0.0), 3.0, m, LABEL);
        }
    }
    if spec.vertex_labels {
        svg.label_toward(o, p(-1.0, 1.0), 3.0, "O", VERTEX_SIZE);
    }
    Ok(())
}

pub fn render(spec: &ShapeSpec) -> Result<RenderedDiagram, DiagramError> {
    let mut svg = Svg::new();
    match spec.shape {
        ShapeKind::Rectangle
        | ShapeKind::Parallelogram
        | ShapeKind::Trapezoid
        | ShapeKind::Rhombus
        | ShapeKind::Kite => {
            quad(spec, &mut svg)?;
        }
        ShapeKind::Cube | ShapeKind::Cuboid => box_solid(spec, &mut svg)?,
        ShapeKind::Pyramid => pyramid(spec, &mut svg)?,
        ShapeKind::Cylinder | ShapeKind::Cone | ShapeKind::Sphere => round_solid(spec, &mut svg)?,
        ShapeKind::Prism
        | ShapeKind::RegularPyramid
        | ShapeKind::Tetrahedron
        | ShapeKind::TruncatedPyramid => ring_solid(spec, &mut svg)?,
        ShapeKind::CornerTetrahedron => corner_tetrahedron(spec, &mut svg)?,
        ShapeKind::TruncatedCone => truncated_cone(spec, &mut svg)?,
        ShapeKind::Hemisphere => hemisphere(spec, &mut svg)?,
    }
    let mut alt = shape_name(spec.shape).to_owned();
    if matches!(spec.shape, ShapeKind::Prism | ShapeKind::RegularPyramid) {
        alt.push_str(&format!(", {} oldalú alappal", side_count(spec)?));
    }
    for key in ["a", "b", "c", "m", "r", "s", "d"] {
        if let Some(t) = label(spec, key)
            && t.chars().any(|ch| ch.is_ascii_digit())
        {
            alt.push_str(", ");
            alt.push_str(&plain(t));
        }
    }
    let solid_box = matches!(spec.shape, ShapeKind::Cube | ShapeKind::Cuboid);
    if solid_box && spec.section == Some(SectionKind::Diagonal) {
        alt.push_str(", átlós síkmetszettel");
    } else if solid_box && spec.section == Some(SectionKind::Midpoints) {
        alt.push_str(", élfelező síkmetszettel");
    }
    if solid_box && (spec.space_diagonal || spec.diagonal_angle) {
        alt.push_str(", testátlóval");
    }
    if spec.inscribed_sphere && matches!(spec.shape, ShapeKind::Cube | ShapeKind::Cone) {
        alt.push_str(", beírt gömbbel");
    }
    let (svg, width, height) = svg.finish(8.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu: alt,
    })
}
