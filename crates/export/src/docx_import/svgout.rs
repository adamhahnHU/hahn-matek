//! A tiny vector scene (paths, text, embedded bitmaps) and its SVG writer, shared by the metafile converter
//! ([`super::metafile`], EMF/WMF) and the Word drawing converter ([`super::shapes`], VML/DrawingML), ADR-030.
//!
//! Geometry is flattened to absolute coordinates by the producers, so the writer never emits `transform`s on
//! paths (stroke widths stay what the source said). Every shape carries an explicit `stroke`/`fill`.

use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub(crate) fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// 2D affine matrix `[a c e; b d f]` (SVG order): `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Matrix {
    pub(crate) const IDENTITY: Matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub(crate) fn translate(x: f64, y: f64) -> Self {
        Matrix {
            e: x,
            f: y,
            ..Self::IDENTITY
        }
    }

    pub(crate) fn scale(sx: f64, sy: f64) -> Self {
        Matrix {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }

    /// Rotation by `deg` degrees (clockwise on a y-down page) around `(cx, cy)`.
    pub(crate) fn rotate_around(deg: f64, cx: f64, cy: f64) -> Self {
        let (s, c) = deg.to_radians().sin_cos();
        let r = Matrix {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        };
        Matrix::translate(cx, cy)
            .then_after(&r)
            .then_after(&Matrix::translate(-cx, -cy))
    }

    /// `self ∘ other`: applies `other` first, then `self`.
    pub(crate) fn then_after(&self, other: &Matrix) -> Matrix {
        Matrix {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }

    pub(crate) fn apply(&self, p: Pt) -> Pt {
        Pt::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// Average linear scale (for stroke widths and font sizes).
    pub(crate) fn mean_scale(&self) -> f64 {
        let det = (self.a * self.d - self.b * self.c).abs();
        det.sqrt()
    }

    /// Rotation angle in degrees of the x axis.
    pub(crate) fn angle_deg(&self) -> f64 {
        self.b.atan2(self.a).to_degrees()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Seg {
    M(Pt),
    L(Pt),
    C(Pt, Pt, Pt),
    Z,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stroke {
    /// `#rrggbb`.
    pub color: String,
    pub width: f64,
    /// SVG `stroke-dasharray` in user units.
    pub dash: Option<Vec<f64>>,
    pub arrow_start: bool,
    pub arrow_end: bool,
}

impl Stroke {
    #[cfg(test)]
    pub(crate) fn solid(color: &str, width: f64) -> Self {
        Stroke {
            color: color.to_string(),
            width,
            dash: None,
            arrow_start: false,
            arrow_end: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Elem {
    Path {
        segs: Vec<Seg>,
        stroke: Option<Stroke>,
        /// `#rrggbb`.
        fill: Option<String>,
        even_odd: bool,
    },
    Text {
        at: Pt,
        size: f64,
        text: String,
        color: String,
        bold: bool,
        italic: bool,
        /// `start` / `middle` / `end`.
        anchor: &'static str,
        /// Degrees, clockwise.
        rotate: f64,
        family: Option<String>,
    },
    Image {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        /// `data:` URL (PNG or JPEG).
        href: String,
    },
}

/// Ellipse inscribed in the box as four cubic Béziers, mapped through `m`.
pub(crate) fn ellipse_segs(x0: f64, y0: f64, x1: f64, y1: f64, m: &Matrix) -> Vec<Seg> {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (rx, ry) = ((x1 - x0).abs() / 2.0, (y1 - y0).abs() / 2.0);
    arc_segs(cx, cy, rx, ry, 0.0, 360.0, true, m)
}

/// Elliptical arc around `(cx, cy)` from `start` sweeping `sweep` degrees (positive = clockwise on a y-down page),
/// as cubic Béziers mapped through `m`. `move_first`: begin with a move-to (otherwise a line-to the start).
#[allow(clippy::too_many_arguments)]
pub(crate) fn arc_segs(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    start: f64,
    sweep: f64,
    move_first: bool,
    m: &Matrix,
) -> Vec<Seg> {
    let mut out = Vec::new();
    let n = ((sweep.abs() / 90.0).ceil() as usize).clamp(1, 8);
    let step = sweep.to_radians() / n as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |t: f64| Pt::new(cx + rx * t.cos(), cy + ry * t.sin());
    let mut t = start.to_radians();
    let p0 = m.apply(at(t));
    out.push(if move_first { Seg::M(p0) } else { Seg::L(p0) });
    for _ in 0..n {
        let t2 = t + step;
        let (s1, c1) = t.sin_cos();
        let (s2, c2) = t2.sin_cos();
        let c1p = Pt::new(cx + rx * (c1 - k * s1), cy + ry * (s1 + k * c1));
        let c2p = Pt::new(cx + rx * (c2 + k * s2), cy + ry * (s2 - k * c2));
        out.push(Seg::C(m.apply(c1p), m.apply(c2p), m.apply(at(t2))));
        t = t2;
    }
    if sweep.abs() >= 359.999 {
        out.push(Seg::Z);
    }
    out
}

/// Axis-aligned box mapped through `m` as a closed path.
pub(crate) fn rect_segs(x0: f64, y0: f64, x1: f64, y1: f64, m: &Matrix) -> Vec<Seg> {
    vec![
        Seg::M(m.apply(Pt::new(x0, y0))),
        Seg::L(m.apply(Pt::new(x1, y0))),
        Seg::L(m.apply(Pt::new(x1, y1))),
        Seg::L(m.apply(Pt::new(x0, y1))),
        Seg::Z,
    ]
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl BBox {
    pub(crate) fn width(&self) -> f64 {
        self.x1 - self.x0
    }
    pub(crate) fn height(&self) -> f64 {
        self.y1 - self.y0
    }
}

/// Bounding box of everything drawn (text approximated by its em box).
pub(crate) fn bbox(elems: &[Elem]) -> Option<BBox> {
    let mut b: Option<BBox> = None;
    let mut add = |p: Pt| {
        if !p.x.is_finite() || !p.y.is_finite() {
            return;
        }
        b = Some(match b {
            None => BBox {
                x0: p.x,
                y0: p.y,
                x1: p.x,
                y1: p.y,
            },
            Some(o) => BBox {
                x0: o.x0.min(p.x),
                y0: o.y0.min(p.y),
                x1: o.x1.max(p.x),
                y1: o.y1.max(p.y),
            },
        });
    };
    for e in elems {
        match e {
            Elem::Path { segs, stroke, .. } => {
                let pad = stroke.as_ref().map_or(0.0, |s| s.width / 2.0);
                for s in segs {
                    let pts: &[Pt] = match s {
                        Seg::M(p) | Seg::L(p) => std::slice::from_ref(p),
                        Seg::C(a, b2, c) => &[*a, *b2, *c],
                        Seg::Z => &[],
                    };
                    for p in pts {
                        add(Pt::new(p.x - pad, p.y - pad));
                        add(Pt::new(p.x + pad, p.y + pad));
                    }
                }
            }
            Elem::Text {
                at,
                size,
                text,
                anchor,
                ..
            } => {
                let w = text.chars().count() as f64 * size * 0.6;
                let x0 = match *anchor {
                    "middle" => at.x - w / 2.0,
                    "end" => at.x - w,
                    _ => at.x,
                };
                add(Pt::new(x0, at.y - size * 0.85));
                add(Pt::new(x0 + w, at.y + size * 0.25));
            }
            Elem::Image { x, y, w, h, .. } => {
                add(Pt::new(*x, *y));
                add(Pt::new(x + w, y + h));
            }
        }
    }
    b
}

pub(crate) fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn num(v: f64) -> String {
    // A corrupt transform can overflow; never write `NaN`/`inf` into the picture.
    if !v.is_finite() {
        return "0".to_string();
    }
    let r = (v * 100.0).round() / 100.0;
    if r == r.trunc() && r.abs() < 1e12 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn path_d(segs: &[Seg]) -> String {
    let mut d = String::new();
    for s in segs {
        match s {
            Seg::M(p) => {
                let _ = write!(d, "M{} {}", num(p.x), num(p.y));
            }
            Seg::L(p) => {
                let _ = write!(d, "L{} {}", num(p.x), num(p.y));
            }
            Seg::C(a, b, c) => {
                let _ = write!(
                    d,
                    "C{} {} {} {} {} {}",
                    num(a.x),
                    num(a.y),
                    num(b.x),
                    num(b.y),
                    num(c.x),
                    num(c.y)
                );
            }
            Seg::Z => d.push('Z'),
        }
    }
    d
}

/// An arrowhead at `tip` pointing away from `from`, as a filled triangle.
fn arrow_head(from: Pt, tip: Pt, width: f64, color: &str) -> Option<String> {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let size = (width * 4.0).max(3.0);
    let base = Pt::new(tip.x - ux * size, tip.y - uy * size);
    let half = size * 0.45;
    let l = Pt::new(base.x - uy * half, base.y + ux * half);
    let r = Pt::new(base.x + uy * half, base.y - ux * half);
    Some(format!(
        r#"<path d="M{} {}L{} {}L{} {}Z" fill="{color}" stroke="none"/>"#,
        num(tip.x),
        num(tip.y),
        num(l.x),
        num(l.y),
        num(r.x),
        num(r.y)
    ))
}

/// First segment direction (start point, next point) and last (previous point, end point) of a path.
fn path_ends(segs: &[Seg]) -> Option<((Pt, Pt), (Pt, Pt))> {
    let mut pts: Vec<Pt> = Vec::new();
    for s in segs {
        match s {
            Seg::M(p) | Seg::L(p) => pts.push(*p),
            Seg::C(a, b, c) => {
                pts.push(*a);
                pts.push(*b);
                pts.push(*c);
            }
            Seg::Z => {}
        }
    }
    let first = *pts.first()?;
    let second = *pts.iter().find(|p| **p != first)?;
    let last = *pts.last()?;
    let before = *pts.iter().rev().find(|p| **p != last)?;
    Some(((second, first), (before, last)))
}

/// Writes the scene as a standalone SVG. `size_mm`: printed size; `None` = derived from the view box (pt units).
/// `min_stroke`: hairlines are widened to this (in user units) so they survive printing.
pub(crate) fn write_svg(elems: &[Elem], view: BBox, size_mm: Option<(f64, f64)>, min_stroke: f64) -> String {
    let (wmm, hmm) = size_mm.unwrap_or((view.width() * 25.4 / 72.0, view.height() * 25.4 / 72.0));
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="{} {} {} {}">"#,
        num(wmm.max(1.0)),
        num(hmm.max(1.0)),
        num(view.x0),
        num(view.y0),
        num(view.width().max(1e-3)),
        num(view.height().max(1e-3))
    );
    let _ = write!(
        out,
        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ffffff" stroke="none"/>"##,
        num(view.x0),
        num(view.y0),
        num(view.width()),
        num(view.height())
    );
    for e in elems {
        match e {
            Elem::Path {
                segs,
                stroke,
                fill,
                even_odd,
            } => {
                if segs.len() < 2 {
                    continue;
                }
                let fill_attr = fill.as_deref().unwrap_or("none");
                let (stroke_attr, width, dash) = match stroke {
                    Some(s) => (s.color.as_str(), s.width.max(min_stroke), s.dash.as_ref()),
                    None => ("none", 0.0, None),
                };
                let _ = write!(
                    out,
                    r#"<path d="{}" fill="{fill_attr}" stroke="{stroke_attr}""#,
                    path_d(segs)
                );
                if stroke.is_some() {
                    let _ = write!(
                        out,
                        r#" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,
                        num(width)
                    );
                }
                if let Some(d) = dash
                    && !d.is_empty()
                {
                    let list: Vec<String> = d.iter().map(|v| num(v * width.max(min_stroke))).collect();
                    let _ = write!(out, r#" stroke-dasharray="{}""#, list.join(" "));
                }
                if *even_odd {
                    out.push_str(r#" fill-rule="evenodd""#);
                }
                out.push_str("/>");
                if let Some(s) = stroke
                    && (s.arrow_start || s.arrow_end)
                    && let Some(((s1, s0), (e0, e1))) = path_ends(segs)
                {
                    if s.arrow_start
                        && let Some(h) = arrow_head(s1, s0, width, &s.color)
                    {
                        out.push_str(&h);
                    }
                    if s.arrow_end
                        && let Some(h) = arrow_head(e0, e1, width, &s.color)
                    {
                        out.push_str(&h);
                    }
                }
            }
            Elem::Text {
                at,
                size,
                text,
                color,
                bold,
                italic,
                anchor,
                rotate,
                family,
            } => {
                if text.trim().is_empty() {
                    continue;
                }
                let fam = family
                    .as_deref()
                    .map_or_else(String::new, |f| format!("{}, ", escape_xml(f)));
                let _ = write!(
                    out,
                    r#"<text x="{}" y="{}" font-size="{}" font-family="{fam}serif" fill="{color}" text-anchor="{anchor}""#,
                    num(at.x),
                    num(at.y),
                    num(size.max(0.1))
                );
                if *bold {
                    out.push_str(r#" font-weight="bold""#);
                }
                if *italic {
                    out.push_str(r#" font-style="italic""#);
                }
                if rotate.abs() > 0.01 {
                    let _ = write!(
                        out,
                        r#" transform="rotate({} {} {})""#,
                        num(*rotate),
                        num(at.x),
                        num(at.y)
                    );
                }
                let _ = write!(out, r#" xml:space="preserve">{}</text>"#, escape_xml(text));
            }
            Elem::Image { x, y, w, h, href } => {
                let _ = write!(
                    out,
                    r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" href="{}"/>"#,
                    num(*x),
                    num(*y),
                    num(*w),
                    num(*h),
                    escape_xml(href)
                );
            }
        }
    }
    out.push_str("</svg>");
    out
}

/// A neutral picture with a short Hungarian notice, used in place of a figure that could not be converted (the
/// original file is kept next to it in the assets folder).
pub(crate) fn placeholder_svg(lines: &[&str]) -> String {
    let mut out = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="80mm" height="30mm" viewBox="0 0 240 90"><rect x="1" y="1" width="238" height="88" fill="#ffffff" stroke="#000000" stroke-width="1" stroke-dasharray="4 3"/>"##,
    );
    let start = 45.0 - (lines.len() as f64 - 1.0) * 8.0;
    for (i, l) in lines.iter().enumerate() {
        let _ = write!(
            out,
            r##"<text x="120" y="{}" font-size="11" font-family="sans-serif" fill="#000000" text-anchor="middle">{}</text>"##,
            num(start + i as f64 * 16.0 + 4.0),
            escape_xml(l)
        );
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_composition_and_svg() {
        let m = Matrix::translate(10.0, 0.0).then_after(&Matrix::scale(2.0, 2.0));
        assert_eq!(m.apply(Pt::new(1.0, 1.0)), Pt::new(12.0, 2.0));
        let elems = vec![Elem::Path {
            segs: vec![Seg::M(Pt::new(0.0, 0.0)), Seg::L(Pt::new(10.0, 10.0))],
            stroke: Some(Stroke::solid("#000000", 1.0)),
            fill: None,
            even_odd: false,
        }];
        let b = bbox(&elems).unwrap();
        let svg = write_svg(&elems, b, None, 0.5);
        assert!(svg.contains(r#"d="M0 0L10 10""#), "{svg}");
        assert!(svg.contains(r##"stroke="#000000""##));
        assert!(roxmltree::Document::parse(&svg).is_ok());
        assert!(roxmltree::Document::parse(&placeholder_svg(&["Árvíztűrő", "<b>"])).is_ok());
    }
}
