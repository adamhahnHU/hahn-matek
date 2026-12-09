//! B. Háromszögek és euklideszi geometria.

use std::f64::consts::FRAC_PI_2;

use crate::draw::{altitude, angle_arc, equal_ticks, right_angle_mark};
use crate::geom::{P, Rect, p};
use crate::spec::is_blank;
use crate::svg::{LABEL, MAIN, Stroke, Svg, plain};
use crate::{DiagramError, RenderedDiagram, TriangleSpec, TriangleTemplate, Vertex};

const FIT_W: f64 = 340.0;
const FIT_H: f64 = 240.0;
const VERTEX_SIZE: f64 = 16.0;
/// Blank-label id suffixes per vertex / opposite side.
const LETTERS: [&str; 3] = ["a", "b", "c"];

/// Side lengths after enforcing the template (right: `c = √(a² + b²)`; isosceles: `b = a`; equilateral: all `a`).
pub fn effective_sides(t: TriangleTemplate, s: [f64; 3]) -> Result<[f64; 3], DiagramError> {
    let [a, b, c] = s;
    let sides = match t {
        TriangleTemplate::Right => [a, b, a.hypot(b)],
        TriangleTemplate::General => [a, b, c],
        TriangleTemplate::Isosceles => [a, a, c],
        TriangleTemplate::Equilateral => [a, a, a],
    };
    if sides.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err(DiagramError::InvalidTriangle);
    }
    let [a, b, c] = sides;
    let eps = 1e-9 * (a + b + c);
    if a + b <= c + eps || a + c <= b + eps || b + c <= a + eps {
        return Err(DiagramError::InvalidTriangle);
    }
    Ok(sides)
}

fn template_name(t: TriangleTemplate) -> &'static str {
    match t {
        TriangleTemplate::Right => "Derékszögű",
        TriangleTemplate::General => "Általános",
        TriangleTemplate::Isosceles => "Egyenlő szárú",
        TriangleTemplate::Equilateral => "Egyenlő oldalú",
    }
}

fn idx(v: Vertex) -> usize {
    match v {
        Vertex::A => 0,
        Vertex::B => 1,
        Vertex::C => 2,
    }
}

/// Lowercase index letter for `m_a`, `s_a`, `f_a` (from a one-letter vertex name, else a/b/c).
fn index_letter(spec: &TriangleSpec, i: usize) -> String {
    let name = spec.vertex_labels[i].trim();
    if name.chars().count() == 1 && name.chars().all(char::is_alphabetic) {
        name.to_lowercase()
    } else {
        ["a", "b", "c"][i].to_owned()
    }
}

pub(crate) fn circumcenter(a: P, b: P, c: P) -> (P, f64) {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    let (a2, b2, c2) = (a.dot(a), b.dot(b), c.dot(c));
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let o = p(ux, uy);
    (o, o.dist(a))
}

pub(crate) fn incircle(v: &[P; 3]) -> (P, f64) {
    let la = v[1].dist(v[2]);
    let lb = v[0].dist(v[2]);
    let lc = v[0].dist(v[1]);
    let per = la + lb + lc;
    let ctr = (v[0] * la + v[1] * lb + v[2] * lc) * (1.0 / per);
    let area = ((v[1] - v[0]).cross(v[2] - v[0])).abs() / 2.0;
    (ctr, 2.0 * area / per)
}

/// Vertex positions (screen coordinates, before scaling) with the base side horizontal at the bottom.
pub(crate) fn layout(t: TriangleTemplate, [a, b, c]: [f64; 3]) -> [P; 3] {
    let cx = (c * c + b * b - a * a) / (2.0 * c);
    let cy = (b * b - cx * cx).max(0.0).sqrt();
    let v = [p(0.0, 0.0), p(c, 0.0), p(cx, -cy)];
    // Base: side c for the templates, the longest side for a general triangle (ties prefer c, then a).
    let base = if t == TriangleTemplate::General {
        if a > c && a >= b {
            0
        } else if b > c && b > a {
            1
        } else {
            2
        }
    } else {
        2
    };
    // Base endpoints in counterclockwise order: side a = B→C, side b = C→A, side c = A→B.
    let (i, j) = [(1, 2), (2, 0), (0, 1)][base];
    let ang = (v[j] - v[i]).angle();
    let (sn, cs) = (-ang).sin_cos();
    v.map(|q| {
        let d = q - v[i];
        p(d.x * cs - d.y * sn, d.x * sn + d.y * cs)
    })
}

pub fn render(spec: &TriangleSpec) -> Result<RenderedDiagram, DiagramError> {
    let sides = effective_sides(spec.template, spec.sides)?;
    let raw = layout(spec.template, sides);

    // Fit (including the circumcircle and altitude feet when drawn).
    let mut ext = Rect::empty();
    for q in raw {
        ext.include(q);
    }
    if spec.circumcircle {
        let (o, r) = circumcenter(raw[0], raw[1], raw[2]);
        ext.include(o - p(r, r));
        ext.include(o + p(r, r));
    }
    if let Some(vx) = spec.altitude {
        let i = idx(vx);
        let (f, _) = crate::geom::foot(raw[i], raw[(i + 1) % 3], raw[(i + 2) % 3]);
        ext.include(f);
    }
    let s = (FIT_W / ext.w().max(1e-9)).min(FIT_H / ext.h().max(1e-9));
    let v = raw.map(|q| p((q.x - ext.x0) * s, (q.y - ext.y0) * s));

    let mut svg = Svg::new();
    let (inc, inr) = incircle(&v);
    let min_side = (0..3)
        .map(|i| v[i].dist(v[(i + 1) % 3]))
        .fold(f64::INFINITY, f64::min);

    if spec.circumcircle {
        let (o, r) = circumcenter(v[0], v[1], v[2]);
        svg.circle(o, r, &Stroke::solid(1.0), "none");
        svg.dot(o, 2.2);
        svg.label_toward(o, p(1.0, -1.0), 3.0, "K", LABEL);
    }
    if spec.incircle {
        svg.circle(inc, inr, &Stroke::solid(1.0), "none");
        svg.dot(inc, 2.2);
        svg.label_toward(inc, p(1.0, 1.0), 3.0, "O", LABEL);
    }

    svg.polygon(&v, &MAIN, "none");

    let right = spec.template == TriangleTemplate::Right;
    // Angles.
    for i in 0..3 {
        let (u, w) = (v[(i + 1) % 3], v[(i + 2) % 3]);
        let du = (u - v[i]).norm();
        let dw = (w - v[i]).norm();
        let theta = du.dot(dw).clamp(-1.0, 1.0).acos();
        let bis = (du + dw).norm();
        let r = (0.22 * v[i].dist(u).min(v[i].dist(w))).clamp(12.0, 26.0);
        let is_right_mark = right && i == 2 && spec.right_angle_mark;
        if is_right_mark {
            right_angle_mark(&mut svg, v[i], du, dw, (0.12 * min_side).clamp(10.0, 16.0));
        } else if spec.angle_arcs[i] {
            angle_arc(&mut svg, v[i], u, w, r);
        }
        let label = spec.angle_labels[i].trim();
        let blank = is_blank(spec.blank_labels.as_ref(), &format!("angle_{}", LETTERS[i]));
        if !label.is_empty() || blank {
            let mut d = if is_right_mark { 24.0 } else { r + 4.0 };
            if theta < FRAC_PI_2 {
                d = d.max(9.0 / (theta / 2.0).sin().max(0.05));
            }
            d = d.min(0.5 * v[i].dist(u).min(v[i].dist(w))).max(10.0);
            if blank {
                svg.blank_toward(v[i], bis, d + 2.0, label, LABEL);
            } else {
                svg.label_toward(v[i], bis, d - 6.0, label, LABEL);
            }
        }
    }

    // Altitude, median, bisector.
    if let Some(vx) = spec.altitude {
        let i = idx(vx);
        let label = format!("m_{}", index_letter(spec, i));
        altitude(&mut svg, v[i], v[(i + 1) % 3], v[(i + 2) % 3], &label, LABEL);
    }
    if let Some(vx) = spec.median {
        let i = idx(vx);
        let (u, w) = (v[(i + 1) % 3], v[(i + 2) % 3]);
        let m = u.mid(w);
        svg.line(v[i], m, &Stroke::solid(1.0));
        equal_ticks(&mut svg, u, m, 1);
        equal_ticks(&mut svg, m, w, 1);
        let dir = (m - v[i]).norm().perp();
        let dir = if dir.dot(u - m) > 0.0 { dir } else { -dir };
        svg.label_toward(
            v[i].lerp(m, 0.55),
            dir,
            3.0,
            &format!("s_{}", index_letter(spec, i)),
            LABEL,
        );
    }
    if let Some(vx) = spec.bisector {
        let i = idx(vx);
        let (u, w) = (v[(i + 1) % 3], v[(i + 2) % 3]);
        let (lu, lw) = (v[i].dist(u), v[i].dist(w));
        let d = u.lerp(w, lu / (lu + lw));
        svg.line(v[i], d, &Stroke::dash(1.0, "8 2 2 2"));
        let dir = (d - v[i]).norm().perp();
        let dir = if dir.dot(w - d) > 0.0 { dir } else { -dir };
        svg.label_toward(
            v[i].lerp(d, 0.6),
            dir,
            3.0,
            &format!("f_{}", index_letter(spec, i)),
            LABEL,
        );
    }

    // Side labels at midpoints, pushed outward.
    let blanks = spec.blank_labels.as_ref();
    for i in 0..3 {
        let label = spec.side_labels[i].trim();
        let blank = is_blank(blanks, &format!("side_{}", LETTERS[i]));
        if label.is_empty() && !blank {
            continue;
        }
        let (u, w) = (v[(i + 1) % 3], v[(i + 2) % 3]);
        let m = u.mid(w);
        let n = (w - u).perp().norm();
        let n = if n.dot(v[i] - m) > 0.0 { -n } else { n };
        if blank {
            svg.blank_toward(m, n, 5.0, label, LABEL);
        } else {
            svg.label_toward(m, n, 5.0, label, LABEL);
        }
    }

    // Vertex labels outside, along the external bisector direction.
    for (i, vi) in v.iter().enumerate() {
        let label = spec.vertex_labels[i].trim();
        let blank = is_blank(blanks, &format!("vertex_{}", LETTERS[i]));
        if label.is_empty() && !blank {
            continue;
        }
        let dir = (*vi - inc).norm();
        let gap = if spec.circumcircle { 6.0 } else { 4.0 };
        if blank {
            svg.blank_toward(*vi, dir, gap, "", VERTEX_SIZE);
        } else {
            svg.label_toward(*vi, dir, gap, label, VERTEX_SIZE);
        }
    }

    let mut alt = format!("{} háromszög", template_name(spec.template));
    let dims: Vec<String> = spec
        .side_labels
        .iter()
        .map(|l| plain(l.trim()))
        .filter(|l| l.chars().any(|c| c.is_ascii_digit()))
        .collect();
    if !dims.is_empty() {
        alt.push_str(", ");
        alt.push_str(&dims.join(", "));
    }
    let (svg, width, height) = svg.finish(8.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu: alt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_labels_hide_values_and_draw_boxes() {
        let Some(crate::DiagramSpec::Triangle(mut spec)) = crate::default_spec("triangle") else {
            panic!("default triangle");
        };
        spec.side_labels[2] = "c = 10 cm".into();
        let plain = render(&spec).unwrap().svg;
        assert!(plain.contains("10 cm"));
        let boxes = |svg: &str| svg.matches("<rect").count();
        spec.blank_labels = Some(vec!["side_c".into(), "vertex_a".into()]);
        let filled = render(&spec).unwrap().svg;
        assert!(!filled.contains("10 cm"), "{filled}");
        assert!(filled.contains("</tspan> =</text>"), "keeps the name `c =`");
        assert_eq!(boxes(&filled), boxes(&plain) + 2);
        assert!(!filled.contains(">A</text>"), "vertex A replaced by a box");
    }

    #[test]
    fn invalid_triangles_rejected() {
        let g = TriangleTemplate::General;
        assert_eq!(
            effective_sides(g, [1.0, 2.0, 3.0]),
            Err(DiagramError::InvalidTriangle)
        );
        assert_eq!(
            effective_sides(g, [1.0, 1.0, 5.0]),
            Err(DiagramError::InvalidTriangle)
        );
        assert_eq!(
            effective_sides(g, [0.0, 1.0, 1.0]),
            Err(DiagramError::InvalidTriangle)
        );
        assert_eq!(
            effective_sides(g, [-3.0, 4.0, 5.0]),
            Err(DiagramError::InvalidTriangle)
        );
        assert_eq!(
            effective_sides(g, [f64::NAN, 4.0, 5.0]),
            Err(DiagramError::InvalidTriangle)
        );
        assert_eq!(
            effective_sides(TriangleTemplate::Isosceles, [2.0, 9.0, 4.0]),
            Err(DiagramError::InvalidTriangle)
        );
        assert!(effective_sides(g, [3.0, 4.0, 5.0]).is_ok());
        assert!(effective_sides(TriangleTemplate::Isosceles, [2.0, 9.0, 3.9]).is_ok());
        let r = effective_sides(TriangleTemplate::Right, [6.0, 8.0, 1.0]).unwrap();
        assert!((r[2] - 10.0).abs() < 1e-12);
    }

    #[test]
    fn layout_puts_base_at_bottom() {
        let v = layout(TriangleTemplate::General, [7.0, 4.0, 5.0]);
        // Side a (B–C) is the longest → horizontal, A above it.
        assert!((v[1].y - v[2].y).abs() < 1e-9);
        assert!(v[0].y < v[1].y);
        let v = layout(TriangleTemplate::Right, [6.0, 8.0, 10.0]);
        assert!((v[0].y - v[1].y).abs() < 1e-9 && v[2].y < 0.0);
    }
}
