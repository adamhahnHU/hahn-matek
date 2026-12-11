//! Drawings made with Word's own shapes → a vector scene ([`super::svgout`]) in points, ADR-030.
//!
//! VML (`w:pict`: `v:group`, `v:line`, `v:rect`, `v:roundrect`, `v:oval`, `v:polyline`, `v:curve`, `v:arc`,
//! `v:shape` with a path or a known shape type, `v:textbox`) and DrawingML (`wps:wsp` with `prstGeom` or
//! `custGeom`, `wpg:wgp` groups, `wpc:wpc` canvases, `wps:txbx` text boxes, pictures inside groups) are converted
//! with their geometry, stroke (colour, width, dashes, arrowheads), fill and text-box text (point labels such as
//! `A`, `B`). Anything else (formulas in VML paths, WordArt, charts, SmartArt, ink, picture fills) is skipped and
//! the drawing is marked `partial`, so the importer can tell the teacher.

use std::collections::HashMap;

use roxmltree::Node;

use super::ns::{Ns, attr, child, descendant, is};
use super::svgout::{Elem, Matrix, Pt, Seg, Stroke, arc_segs, bbox, ellipse_segs, rect_segs};

/// A converted drawing, in points (absolute page-ish coordinates of its frame).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Drawing {
    pub elems: Vec<Elem>,
    /// Something visible could not be converted.
    pub partial: bool,
    /// Placed inline with the text (no position of its own).
    pub inline: bool,
}

impl Drawing {
    pub(crate) fn translate(&mut self, dx: f64, dy: f64) {
        let mv = |p: &mut Pt| {
            p.x += dx;
            p.y += dy;
        };
        for e in &mut self.elems {
            match e {
                Elem::Path { segs, .. } => {
                    for s in segs {
                        match s {
                            Seg::M(p) | Seg::L(p) => mv(p),
                            Seg::C(a, b, c) => {
                                mv(a);
                                mv(b);
                                mv(c);
                            }
                            Seg::Z => {}
                        }
                    }
                }
                Elem::Text { at, .. } => mv(at),
                Elem::Image { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
            }
        }
    }
}

/// Resolves a picture relationship id to a `data:` URL (PNG/JPEG/SVG) for pictures inside drawings.
pub(crate) type ImageResolver<'r> = dyn FnMut(&str) -> Option<String> + 'r;

const DEFAULT_TEXT_PT: f64 = 11.0;
const EMU_PER_PT: f64 = 12_700.0;

// ------------------------------------------------------------------ shared helpers

/// `#rgb`, `#rrggbb`, `#4f81bd [3204]`, named colours → `#rrggbb`.
fn css_color(v: &str) -> Option<String> {
    let v = v.split_whitespace().next()?.trim();
    if let Some(hex) = v.strip_prefix('#') {
        let hex: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
        return match hex.len() {
            6 => Some(format!("#{}", hex.to_ascii_lowercase())),
            3 => {
                let mut s = String::from("#");
                for c in hex.chars() {
                    s.push(c.to_ascii_lowercase());
                    s.push(c.to_ascii_lowercase());
                }
                Some(s)
            }
            _ => None,
        };
    }
    let named = match v.to_ascii_lowercase().as_str() {
        "black" | "windowtext" | "windowframe" | "buttontext" | "infotext" => "#000000",
        "white" | "window" | "background" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "lime" => "#00ff00",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "gray" | "grey" => "#808080",
        "silver" => "#c0c0c0",
        "maroon" => "#800000",
        "navy" => "#000080",
        "olive" => "#808000",
        "purple" => "#800080",
        "teal" => "#008080",
        "aqua" | "cyan" => "#00ffff",
        "fuchsia" | "magenta" => "#ff00ff",
        "none" => return None,
        _ => "#000000",
    };
    Some(named.to_string())
}

/// Text of a text box (`w:txbxContent`): one entry per paragraph, plus the first run's size and alignment.
fn textbox_lines(content: Node<'_, '_>) -> (Vec<String>, f64, bool, &'static str) {
    let mut lines = Vec::new();
    let mut size = None;
    let mut bold = false;
    let mut anchor = "start";
    for p in content.descendants().filter(|n| is(*n, Ns::W, "p")) {
        let mut s = String::new();
        for n in p.descendants() {
            if (is(n, Ns::W, "t") || is(n, Ns::M, "t"))
                && let Some(t) = n.text()
            {
                s.push_str(t);
            } else if is(n, Ns::W, "tab") {
                s.push(' ');
            }
            if size.is_none()
                && is(n, Ns::W, "sz")
                && let Some(v) = attr(n, Ns::W, "val").and_then(|v| v.parse::<f64>().ok())
            {
                size = Some(v / 2.0);
            }
            if is(n, Ns::W, "b") && super::ns::on_off(n, Ns::W) {
                bold = true;
            }
        }
        if let Some(jc) = child(p, Ns::W, "pPr")
            .and_then(|pr| child(pr, Ns::W, "jc"))
            .and_then(|j| attr(j, Ns::W, "val"))
        {
            anchor = match jc {
                "center" => "middle",
                "right" | "end" => "end",
                _ => anchor,
            };
        }
        lines.push(s);
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    (lines, size.unwrap_or(DEFAULT_TEXT_PT), bold, anchor)
}

/// Text lines laid out inside a local box `(x0, y0)–(x1, y1)` (insets already applied), mapped through `m`.
#[allow(clippy::too_many_arguments)]
fn place_text(
    out: &mut Vec<Elem>,
    lines: &[String],
    size: f64,
    bold: bool,
    anchor: &'static str,
    m: &Matrix,
    x0: f64,
    x1: f64,
    top: f64,
    color: &str,
) {
    let rotate = m.angle_deg();
    let x = match anchor {
        "middle" => (x0 + x1) / 2.0,
        "end" => x1,
        _ => x0,
    };
    for (i, l) in lines.iter().enumerate() {
        if l.trim().is_empty() {
            continue;
        }
        // `size` is in points; the local box may be in another unit, so place by local point offsets.
        let at = m.apply(Pt::new(x, top));
        let down = size * (0.85 + 1.2 * i as f64);
        let (s, c) = rotate.to_radians().sin_cos();
        out.push(Elem::Text {
            at: Pt::new(at.x - s * down, at.y + c * down),
            size,
            text: l.clone(),
            color: color.to_string(),
            bold,
            italic: false,
            anchor,
            rotate: if rotate.abs() < 0.01 { 0.0 } else { rotate },
            family: None,
        });
    }
}

// ------------------------------------------------------------------ VML

/// One VML `v:shapetype` definition (for `v:shape type="#…"`).
#[derive(Debug, Clone, Default)]
pub(crate) struct ShapeType {
    path: Option<String>,
    coordsize: Option<(f64, f64)>,
    coordorigin: Option<(f64, f64)>,
    spt: Option<u32>,
}

/// The document's shape types by id.
pub(crate) type ShapeTypes = HashMap<String, ShapeType>;

fn spt_of(n: Node<'_, '_>) -> Option<u32> {
    n.attributes()
        .find(|a| a.name() == "spt")
        .and_then(|a| a.value().parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0 && *v < 10_000.0)
        .map(|v| v.round() as u32)
}

pub(crate) fn collect_shapetypes(root: Node<'_, '_>) -> ShapeTypes {
    root.descendants()
        .filter(|n| is(*n, Ns::V, "shapetype"))
        .filter_map(|n| {
            Some((
                n.attribute("id")?.to_string(),
                ShapeType {
                    path: n.attribute("path").map(str::to_string),
                    coordsize: n.attribute("coordsize").and_then(|v| pair(v, 1.0)),
                    coordorigin: n.attribute("coordorigin").and_then(|v| pair(v, 1.0)),
                    spt: spt_of(n),
                },
            ))
        })
        .collect()
}

fn style_map(style: &str) -> HashMap<String, String> {
    style
        .split(';')
        .filter_map(|kv| {
            let (k, v) = kv.split_once(':')?;
            Some((k.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect()
}

/// A VML length → points; `unitless` = the factor for plain numbers (group coordinates).
fn vml_len(v: &str, unitless: f64) -> Option<f64> {
    let v = v.trim();
    let split = v
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(v.len());
    let (n, unit) = v.split_at(split);
    let n: f64 = n.trim().parse().ok()?;
    let k = match unit.trim() {
        "" => unitless,
        "pt" => 1.0,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        "mm" => 72.0 / 25.4,
        "px" => 0.75,
        "pc" => 12.0,
        "emu" => 1.0 / EMU_PER_PT,
        _ => return None,
    };
    Some(n * k)
}

fn pair(v: &str, unitless: f64) -> Option<(f64, f64)> {
    let mut it = v.split(',');
    let a = it
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or(Some(0.0), |s| vml_len(s, unitless))?;
    let b = it
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or(Some(0.0), |s| vml_len(s, unitless))?;
    Some((a, b))
}

fn on(v: Option<&str>, default: bool) -> bool {
    match v.map(str::trim) {
        Some("f" | "false" | "0" | "off") => false,
        Some("t" | "true" | "1" | "on") => true,
        _ => default,
    }
}

struct VmlCtx {
    /// Parent coordinate space → points.
    m: Matrix,
    /// Inside a group (pictures there are part of the drawing).
    nested: bool,
    /// Factor for plain numbers in the parent space (1 inside groups, which have their own units).
    unitless: f64,
}

pub(crate) fn from_vml(pict: Node<'_, '_>, types: &ShapeTypes, images: &mut ImageResolver<'_>) -> Drawing {
    let mut d = Drawing::default();
    let ctx = VmlCtx {
        m: Matrix::IDENTITY,
        nested: false,
        unitless: 1.0,
    };
    let mut positioned = false;
    for c in pict.children().filter(|n| is(*n, Ns::V, n.tag_name().name())) {
        if c.tag_name().name() == "shapetype" {
            continue;
        }
        if c.attribute("style")
            .is_some_and(|s| s.contains("position:absolute"))
        {
            positioned = true;
        }
        vml_element(c, &ctx, types, &mut d, images);
    }
    d.inline = !positioned;
    d
}

/// Box of a VML element in its parent space: `(left, top, width, height)`.
fn vml_box(n: Node<'_, '_>, ctx: &VmlCtx) -> (f64, f64, f64, f64, HashMap<String, String>) {
    let st = style_map(n.attribute("style").unwrap_or_default());
    let get = |k: &str| st.get(k).and_then(|v| vml_len(v, ctx.unitless));
    let left = get("left").unwrap_or(0.0) + get("margin-left").unwrap_or(0.0);
    let top = get("top").unwrap_or(0.0) + get("margin-top").unwrap_or(0.0);
    let w = get("width").unwrap_or(0.0);
    let h = get("height").unwrap_or(0.0);
    (left, top, w, h, st)
}

/// Rotation (`rotation:30` or fixed-point `…fd`) and flips around the box centre.
fn vml_orient(st: &HashMap<String, String>, l: f64, t: f64, w: f64, h: f64) -> Matrix {
    let (cx, cy) = (l + w / 2.0, t + h / 2.0);
    let mut m = Matrix::IDENTITY;
    if let Some(r) = st.get("rotation") {
        let deg = if let Some(fd) = r.strip_suffix("fd") {
            fd.trim().parse::<f64>().unwrap_or(0.0) / 65_536.0
        } else {
            r.trim().trim_end_matches("deg").parse::<f64>().unwrap_or(0.0)
        };
        if deg.abs() > 0.01 {
            m = Matrix::rotate_around(deg, cx, cy);
        }
    }
    if let Some(f) = st.get("flip") {
        let sx = if f.contains('x') { -1.0 } else { 1.0 };
        let sy = if f.contains('y') { -1.0 } else { 1.0 };
        if sx < 0.0 || sy < 0.0 {
            let flip = Matrix::translate(cx, cy)
                .then_after(&Matrix::scale(sx, sy))
                .then_after(&Matrix::translate(-cx, -cy));
            m = m.then_after(&flip);
        }
    }
    m
}

/// Box-local coordinates (`coordorigin`/`coordsize`, default 0,0 / 1000,1000) → parent space.
fn vml_local(n: Node<'_, '_>, l: f64, t: f64, w: f64, h: f64, default_size: f64) -> Matrix {
    let (ox, oy) = n
        .attribute("coordorigin")
        .and_then(|v| pair(v, 1.0))
        .unwrap_or((0.0, 0.0));
    let (cw, ch) = n
        .attribute("coordsize")
        .and_then(|v| pair(v, 1.0))
        .unwrap_or((default_size, default_size));
    let sx = if cw.abs() > 1e-9 { w / cw } else { 1.0 };
    let sy = if ch.abs() > 1e-9 { h / ch } else { 1.0 };
    Matrix::translate(l, t)
        .then_after(&Matrix::scale(sx, sy))
        .then_after(&Matrix::translate(-ox, -oy))
}

fn vml_stroke(n: Node<'_, '_>, scale: f64) -> Option<Stroke> {
    let sub = child(n, Ns::V, "stroke");
    let stroked = on(n.attribute("stroked"), true) && on(sub.and_then(|s| s.attribute("on")), true);
    if !stroked {
        return None;
    }
    let color = sub
        .and_then(|s| s.attribute("color"))
        .or_else(|| n.attribute("strokecolor"))
        .map_or(Some("#000000".to_string()), css_color)?;
    let width = sub
        .and_then(|s| s.attribute("weight"))
        .or_else(|| n.attribute("strokeweight"))
        .and_then(|v| vml_len(v, 1.0))
        .unwrap_or(0.75)
        * scale;
    let dash = sub.and_then(|s| s.attribute("dashstyle")).and_then(|d| {
        let d = d.to_ascii_lowercase();
        Some(match d.as_str() {
            "solid" => return None,
            "shortdash" | "dash" => vec![4.0, 3.0],
            "shortdot" | "dot" | "1 1" => vec![1.0, 2.0],
            "dashdot" | "shortdashdot" => vec![4.0, 2.0, 1.0, 2.0],
            "longdash" => vec![8.0, 3.0],
            _ => vec![4.0, 3.0],
        })
    });
    let arrow = |k: &str| {
        sub.and_then(|s| s.attribute(k))
            .is_some_and(|v| !v.eq_ignore_ascii_case("none"))
    };
    Some(Stroke {
        color,
        width,
        dash,
        arrow_start: arrow("startarrow"),
        arrow_end: arrow("endarrow"),
    })
}

fn vml_fill(n: Node<'_, '_>, default_on: bool) -> Option<String> {
    let sub = child(n, Ns::V, "fill");
    let filled = on(n.attribute("filled"), default_on) && on(sub.and_then(|s| s.attribute("on")), true);
    if !filled {
        return None;
    }
    sub.and_then(|s| s.attribute("color"))
        .or_else(|| n.attribute("fillcolor"))
        .map_or(Some("#ffffff".to_string()), css_color)
}

/// VML path language → segments (in box-local coordinates, mapped through `m`). `None` on formulas (`@n`) or
/// commands we do not know. Also returns the `nf`/`ns` (no fill / no stroke) flags.
fn vml_path(path: &str, m: &Matrix) -> Option<(Vec<Seg>, bool, bool)> {
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut last_was_sep = true;
    let flush = |cur: &mut String, toks: &mut Vec<String>| {
        if !cur.is_empty() {
            toks.push(std::mem::take(cur));
        }
    };
    for ch in path.chars() {
        if ch.is_ascii_alphabetic() {
            const MULTI: [&str; 10] = ["nf", "ns", "qx", "qy", "at", "ar", "wa", "wr", "ae", "al"];
            let numeric = cur.chars().next().is_some_and(|c| !c.is_ascii_alphabetic());
            let joined = format!("{cur}{}", ch.to_ascii_lowercase());
            let continues = !numeric && !cur.is_empty() && MULTI.iter().any(|m| m.starts_with(&joined));
            if numeric || (!cur.is_empty() && !continues) {
                flush(&mut cur, &mut toks);
            }
            cur.push(ch);
            last_was_sep = false;
        } else if ch == ',' {
            if cur.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                flush(&mut cur, &mut toks);
                toks.push("0".into());
            } else if cur.is_empty() && last_was_sep {
                toks.push("0".into());
            } else {
                flush(&mut cur, &mut toks);
            }
            last_was_sep = true;
        } else if ch.is_whitespace() {
            flush(&mut cur, &mut toks);
        } else if ch == '@' || ch == '#' {
            return None;
        } else {
            if cur.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                flush(&mut cur, &mut toks);
            }
            cur.push(ch);
            last_was_sep = false;
        }
    }
    flush(&mut cur, &mut toks);
    let mut segs = Vec::new();
    let (mut nf, mut ns) = (false, false);
    let mut i = 0;
    let mut pos = Pt::new(0.0, 0.0);
    let mut start = pos;
    let num = |toks: &[String], i: usize| -> Option<f64> { toks.get(i)?.parse().ok() };
    let is_num = |toks: &[String], i: usize| toks.get(i).is_some_and(|t| t.parse::<f64>().is_ok());
    while i < toks.len() {
        let cmd = toks[i].to_ascii_lowercase();
        i += 1;
        match cmd.as_str() {
            "m" | "t" => {
                // omitted values are 0 (`m,l…` = move to 0,0)
                let take = |i: &mut usize| {
                    if is_num(&toks, *i) {
                        *i += 1;
                        num(&toks, *i - 1).unwrap_or(0.0)
                    } else {
                        0.0
                    }
                };
                let x = take(&mut i);
                let y = take(&mut i);
                pos = if cmd == "t" {
                    Pt::new(pos.x + x, pos.y + y)
                } else {
                    Pt::new(x, y)
                };
                start = pos;
                segs.push(Seg::M(m.apply(pos)));
            }
            "l" | "r" => {
                while is_num(&toks, i) && is_num(&toks, i + 1) {
                    let (x, y) = (num(&toks, i)?, num(&toks, i + 1)?);
                    i += 2;
                    pos = if cmd == "r" {
                        Pt::new(pos.x + x, pos.y + y)
                    } else {
                        Pt::new(x, y)
                    };
                    segs.push(Seg::L(m.apply(pos)));
                }
            }
            "c" | "v" => {
                while (0..6).all(|k| is_num(&toks, i + k)) {
                    let v: Vec<f64> = (0..6).filter_map(|k| num(&toks, i + k)).collect();
                    i += 6;
                    let base = if cmd == "v" { pos } else { Pt::new(0.0, 0.0) };
                    let p = |k: usize| Pt::new(base.x + v[k], base.y + v[k + 1]);
                    let (a, b, c) = (p(0), p(2), p(4));
                    pos = c;
                    segs.push(Seg::C(m.apply(a), m.apply(b), m.apply(c)));
                }
            }
            "x" => {
                segs.push(Seg::Z);
                pos = start;
            }
            "e" => {}
            "nf" => nf = true,
            "ns" => ns = true,
            "at" | "ar" | "wa" | "wr" => {
                while (0..8).all(|k| is_num(&toks, i + k)) {
                    let v: Vec<f64> = (0..8).filter_map(|k| num(&toks, i + k)).collect();
                    i += 8;
                    let (l, t, r, b) = (v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3]));
                    let (cx, cy, rx, ry) = ((l + r) / 2.0, (t + b) / 2.0, (r - l) / 2.0, (b - t) / 2.0);
                    if rx < 1e-9 || ry < 1e-9 {
                        continue;
                    }
                    let ang = |x: f64, y: f64| ((y - cy) / ry).atan2((x - cx) / rx).to_degrees();
                    let a0 = ang(v[4], v[5]);
                    let mut a1 = ang(v[6], v[7]);
                    let clockwise = cmd.starts_with('w');
                    if clockwise {
                        while a1 <= a0 {
                            a1 += 360.0;
                        }
                    } else {
                        while a1 >= a0 {
                            a1 -= 360.0;
                        }
                    }
                    let move_first = cmd == "ar" || cmd == "wr" || segs.is_empty();
                    segs.extend(arc_segs(cx, cy, rx, ry, a0, a1 - a0, move_first, m));
                    let end = a1.to_radians();
                    pos = Pt::new(cx + rx * end.cos(), cy + ry * end.sin());
                }
            }
            "qx" | "qy" => {
                let mut x_first = cmd == "qx";
                while is_num(&toks, i) && is_num(&toks, i + 1) {
                    let to = Pt::new(num(&toks, i)?, num(&toks, i + 1)?);
                    i += 2;
                    // quarter ellipse: the tangent at the start is horizontal (qx) or vertical (qy)
                    let corner = if x_first {
                        Pt::new(to.x, pos.y)
                    } else {
                        Pt::new(pos.x, to.y)
                    };
                    let k = 0.552_284_75;
                    let c1 = Pt::new(pos.x + (corner.x - pos.x) * k, pos.y + (corner.y - pos.y) * k);
                    let c2 = Pt::new(to.x + (corner.x - to.x) * k, to.y + (corner.y - to.y) * k);
                    segs.push(Seg::C(m.apply(c1), m.apply(c2), m.apply(to)));
                    pos = to;
                    x_first = !x_first;
                }
            }
            _ => return None,
        }
    }
    Some((segs, nf, ns))
}

/// Built-in geometry for common VML shape types (`o:spt`) whose `v:shapetype` path uses formulas.
fn spt_segs(spt: u32, m: &Matrix, w: f64, h: f64) -> Option<(Vec<Seg>, bool)> {
    let p = |x: f64, y: f64| m.apply(Pt::new(x, y));
    Some(match spt {
        1 | 202 | 75 => (rect_segs(0.0, 0.0, w, h, m), true),
        3 => (ellipse_segs(0.0, 0.0, w, h, m), true),
        5 => (
            vec![
                Seg::M(p(w / 2.0, 0.0)),
                Seg::L(p(w, h)),
                Seg::L(p(0.0, h)),
                Seg::Z,
            ],
            true,
        ),
        6 => (
            vec![Seg::M(p(0.0, 0.0)), Seg::L(p(0.0, h)), Seg::L(p(w, h)), Seg::Z],
            true,
        ),
        4 => (
            vec![
                Seg::M(p(w / 2.0, 0.0)),
                Seg::L(p(w, h / 2.0)),
                Seg::L(p(w / 2.0, h)),
                Seg::L(p(0.0, h / 2.0)),
                Seg::Z,
            ],
            true,
        ),
        20 | 32 => (vec![Seg::M(p(0.0, 0.0)), Seg::L(p(w, h))], false),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn vml_element(
    n: Node<'_, '_>,
    ctx: &VmlCtx,
    types: &ShapeTypes,
    d: &mut Drawing,
    images: &mut ImageResolver<'_>,
) {
    let name = n.tag_name().name();
    // Word's horizontal rule is a separator, not a figure.
    let hr = n.attributes().any(|a| {
        a.name() == "hr" && a.namespace().is_some_and(|u| Ns::O.uris().contains(&u)) && a.value() == "t"
    });
    if hr {
        return;
    }
    let scale = ctx.m.mean_scale();
    match name {
        "group" => {
            let (l, t, w, h, st) = vml_box(n, ctx);
            let orient = vml_orient(&st, l, t, w, h);
            let local = vml_local(n, l, t, w, h, 1000.0);
            let inner = VmlCtx {
                m: ctx.m.then_after(&orient).then_after(&local),
                nested: true,
                unitless: 1.0,
            };
            for c in n.children().filter(|c| is(*c, Ns::V, c.tag_name().name())) {
                vml_element(c, &inner, types, d, images);
            }
        }
        "line" => {
            let from = n
                .attribute("from")
                .and_then(|v| pair(v, ctx.unitless))
                .unwrap_or((0.0, 0.0));
            let to = n
                .attribute("to")
                .and_then(|v| pair(v, ctx.unitless))
                .unwrap_or((10.0, 0.0));
            // A positioned line's from/to are relative to its own margin box.
            let (l, t, _, _, _) = vml_box(n, ctx);
            let segs = vec![
                Seg::M(ctx.m.apply(Pt::new(l + from.0, t + from.1))),
                Seg::L(ctx.m.apply(Pt::new(l + to.0, t + to.1))),
            ];
            if let Some(stroke) = vml_stroke(n, scale) {
                d.elems.push(Elem::Path {
                    segs,
                    stroke: Some(stroke),
                    fill: None,
                    even_odd: false,
                });
            }
        }
        "polyline" => {
            let pts: Vec<f64> = n
                .attribute("points")
                .unwrap_or_default()
                .split([',', ' '])
                .filter(|s| !s.trim().is_empty())
                .filter_map(|s| vml_len(s, ctx.unitless))
                .collect();
            let (l, t, _, _, _) = vml_box(n, ctx);
            let mut segs = Vec::new();
            for (k, [x, y]) in pts.as_chunks::<2>().0.iter().enumerate() {
                let p = ctx.m.apply(Pt::new(l + x, t + y));
                segs.push(if k == 0 { Seg::M(p) } else { Seg::L(p) });
            }
            let closed = pts.len() >= 6 && pts[..2] == pts[pts.len() - 2..];
            push_shape(
                d,
                segs,
                vml_stroke(n, scale),
                if closed { vml_fill(n, true) } else { None },
            );
            vml_text(n, ctx, d);
        }
        "curve" => {
            let get = |k: &str| n.attribute(k).and_then(|v| pair(v, ctx.unitless));
            let (l, t, _, _, _) = vml_box(n, ctx);
            if let (Some(a), Some(b), Some(c1), Some(c2)) =
                (get("from"), get("to"), get("control1"), get("control2"))
            {
                let p = |q: (f64, f64)| ctx.m.apply(Pt::new(l + q.0, t + q.1));
                push_shape(
                    d,
                    vec![Seg::M(p(a)), Seg::C(p(c1), p(c2), p(b))],
                    vml_stroke(n, scale),
                    None,
                );
            } else {
                d.partial = true;
            }
        }
        "rect" | "roundrect" | "oval" | "arc" | "shape" | "image" => {
            let (l, t, w, h, st) = vml_box(n, ctx);
            if st.get("visibility").is_some_and(|v| v == "hidden") {
                return;
            }
            let orient = vml_orient(&st, l, t, w, h);
            let m = ctx.m.then_after(&orient);
            let s = m.mean_scale();
            let fill_default = name != "arc";
            let mut fill = vml_fill(n, fill_default);
            let mut stroke = vml_stroke(n, s);
            let geometry: Option<(Vec<Seg>, bool)> = match name {
                "rect" => Some((rect_segs(l, t, l + w, t + h, &m), true)),
                "oval" => Some((ellipse_segs(l, t, l + w, t + h, &m), true)),
                "roundrect" => {
                    let arc = n
                        .attribute("arcsize")
                        .map(|a| {
                            a.strip_suffix('f')
                                .and_then(|f| f.parse::<f64>().ok())
                                .map_or_else(
                                    || a.trim_end_matches('%').parse::<f64>().unwrap_or(20.0) / 100.0,
                                    |f| f / 65_536.0,
                                )
                        })
                        .unwrap_or(0.2);
                    let r = w.min(h) * arc / 2.0;
                    let mut segs = arc_segs(l + r, t + r, r, r, 180.0, 90.0, true, &m);
                    segs.extend(arc_segs(l + w - r, t + r, r, r, 270.0, 90.0, false, &m));
                    segs.extend(arc_segs(l + w - r, t + h - r, r, r, 0.0, 90.0, false, &m));
                    segs.extend(arc_segs(l + r, t + h - r, r, r, 90.0, 90.0, false, &m));
                    segs.push(Seg::Z);
                    Some((segs, true))
                }
                "arc" => {
                    let a0 = n
                        .attribute("startangle")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(-90.0);
                    let a1 = n
                        .attribute("endangle")
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(0.0);
                    // VML angles: clockwise from 12 o'clock
                    let (cx, cy) = (l + w / 2.0, t + h / 2.0);
                    Some((
                        arc_segs(cx, cy, w / 2.0, h / 2.0, a0 - 90.0, a1 - a0, true, &m),
                        false,
                    ))
                }
                "image" => {
                    d.partial = true;
                    None
                }
                _ => {
                    // `v:shape`: own path, or its shape type's path, or a known type number.
                    if let Some(img) = child(n, Ns::V, "imagedata") {
                        // A top-level picture frame is imported as a picture of its own; inside a group the
                        // picture is part of the drawing.
                        if ctx.nested {
                            let href = attr(img, Ns::R, "id")
                                .or_else(|| attr(img, Ns::O, "relid"))
                                .and_then(&mut *images);
                            let a = m.apply(Pt::new(l, t));
                            let b = m.apply(Pt::new(l + w, t + h));
                            match href {
                                Some(href) => d.elems.push(Elem::Image {
                                    x: a.x.min(b.x),
                                    y: a.y.min(b.y),
                                    w: (b.x - a.x).abs(),
                                    h: (b.y - a.y).abs(),
                                    href,
                                }),
                                None => d.partial = true,
                            }
                        }
                        return;
                    }
                    let ty = n
                        .attribute("type")
                        .map(|t| t.trim_start_matches('#'))
                        .and_then(|t| types.get(t));
                    let (ox, oy) = n
                        .attribute("coordorigin")
                        .and_then(|v| pair(v, 1.0))
                        .or_else(|| ty.and_then(|t| t.coordorigin))
                        .unwrap_or((0.0, 0.0));
                    let (cw, ch) = n
                        .attribute("coordsize")
                        .and_then(|v| pair(v, 1.0))
                        .or_else(|| ty.and_then(|t| t.coordsize))
                        .unwrap_or((21_600.0, 21_600.0));
                    let local = Matrix::translate(l, t)
                        .then_after(&Matrix::scale(
                            if cw.abs() > 1e-9 { w / cw } else { 1.0 },
                            if ch.abs() > 1e-9 { h / ch } else { 1.0 },
                        ))
                        .then_after(&Matrix::translate(-ox, -oy));
                    let lm = m.then_after(&local);
                    let path = n.attribute("path").or_else(|| ty.and_then(|t| t.path.as_deref()));
                    let spt = ty.and_then(|t| t.spt).or_else(|| spt_of(n));
                    let is_textbox = spt == Some(202) || child(n, Ns::V, "textbox").is_some();
                    match path.and_then(|p| vml_path(p, &lm)) {
                        Some((segs, nf, ns)) if !segs.is_empty() => {
                            if nf {
                                fill = None;
                            }
                            if ns {
                                stroke = None;
                            }
                            let closed = segs.iter().any(|s| matches!(s, Seg::Z));
                            Some((segs, closed))
                        }
                        _ => match spt.and_then(|s| spt_segs(s, &lm, cw, ch)) {
                            Some(g) => Some(g),
                            None if is_textbox || path.is_none() => {
                                Some((rect_segs(l, t, l + w, t + h, &m), true))
                            }
                            None => {
                                d.partial = true;
                                None
                            }
                        },
                    }
                }
            };
            if child(n, Ns::V, "textpath").is_some() {
                d.partial = true;
            }
            if let Some((segs, closed)) = geometry {
                push_shape(d, segs, stroke, if closed { fill } else { None });
            }
            vml_text(
                n,
                &VmlCtx {
                    m,
                    nested: ctx.nested,
                    unitless: ctx.unitless,
                },
                d,
            );
        }
        "shapetype" | "fill" | "stroke" | "textbox" | "imagedata" | "path" | "formulas" | "handles"
        | "shadow" | "extrusion" | "skew" | "textpath" => {}
        _ => d.partial = true,
    }
}

fn push_shape(d: &mut Drawing, segs: Vec<Seg>, stroke: Option<Stroke>, fill: Option<String>) {
    if segs.len() < 2 || (stroke.is_none() && fill.is_none()) {
        return;
    }
    d.elems.push(Elem::Path {
        segs,
        stroke,
        fill,
        even_odd: false,
    });
}

/// The text box of a VML shape, laid out inside its box (`m` maps the parent space to points).
fn vml_text(n: Node<'_, '_>, ctx: &VmlCtx, d: &mut Drawing) {
    let Some(tb) = child(n, Ns::V, "textbox") else {
        return;
    };
    let Some(content) = descendant(tb, Ns::W, "txbxContent") else {
        return;
    };
    let (lines, size, bold, anchor) = textbox_lines(content);
    if lines.is_empty() {
        return;
    }
    let (l, t, w, _, _) = vml_box(n, ctx);
    let insets: Vec<f64> = tb
        .attribute("inset")
        .map(|v| {
            v.split(',')
                .map(|s| vml_len(s.trim(), 1.0).unwrap_or(0.0))
                .collect()
        })
        .unwrap_or_default();
    let s = ctx.m.mean_scale().max(1e-9);
    let ins = |k: usize, default: f64| insets.get(k).copied().unwrap_or(default) / s;
    let m = ctx.m;
    // text sizes are absolute points: lay out in the parent space scaled back to points
    let color = "#000000";
    let mut tmp = Vec::new();
    place_text(
        &mut tmp,
        &lines,
        size,
        bold,
        anchor,
        &m,
        l + ins(0, 7.2),
        l + w - ins(2, 7.2),
        t + ins(1, 3.6),
        color,
    );
    d.elems.extend(tmp);
}

// ------------------------------------------------------------------ DrawingML

fn local<'a>(n: Node<'a, '_>) -> &'a str {
    n.tag_name().name()
}

fn kid<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && local(*c) == name)
}

fn emu(v: Option<&str>) -> f64 {
    v.and_then(|s| s.trim().parse::<f64>().ok()).unwrap_or(0.0)
}

/// `a:xfrm` → (off, ext, rot°, flipH, flipV, chOff, chExt).
struct Xfrm {
    off: Pt,
    ext: Pt,
    rot: f64,
    flip_h: bool,
    flip_v: bool,
    ch_off: Option<Pt>,
    ch_ext: Option<Pt>,
}

fn xfrm(n: Option<Node<'_, '_>>) -> Option<Xfrm> {
    let x = n?;
    let pt = |name: &str, a: &str, b: &str| {
        kid(x, name).map(|o| Pt::new(emu(o.attribute(a)), emu(o.attribute(b))))
    };
    Some(Xfrm {
        off: pt("off", "x", "y").unwrap_or(Pt::new(0.0, 0.0)),
        ext: pt("ext", "cx", "cy")?,
        rot: emu(x.attribute("rot")) / 60_000.0,
        flip_h: on(x.attribute("flipH"), false),
        flip_v: on(x.attribute("flipV"), false),
        ch_off: pt("chOff", "x", "y"),
        ch_ext: pt("chExt", "cx", "cy"),
    })
}

/// Placement of a shape box: translate to `off`, then rotate/flip around its centre.
fn place(x: &Xfrm) -> Matrix {
    let (w, h) = (x.ext.x, x.ext.y);
    let mut m = Matrix::translate(x.off.x, x.off.y);
    if x.rot.abs() > 0.01 {
        m = m.then_after(&Matrix::rotate_around(x.rot, w / 2.0, h / 2.0));
    }
    if x.flip_h || x.flip_v {
        let flip = Matrix::translate(w / 2.0, h / 2.0)
            .then_after(&Matrix::scale(
                if x.flip_h { -1.0 } else { 1.0 },
                if x.flip_v { -1.0 } else { 1.0 },
            ))
            .then_after(&Matrix::translate(-w / 2.0, -h / 2.0));
        m = m.then_after(&flip);
    }
    m
}

fn scheme_color(name: &str) -> &'static str {
    match name {
        "bg1" | "lt1" | "bg2" | "lt2" => "#ffffff",
        "accent1" => "#4472c4",
        "accent2" => "#ed7d31",
        "accent3" => "#a5a5a5",
        "accent4" => "#ffc000",
        "accent5" => "#5b9bd5",
        "accent6" => "#70ad47",
        "hlink" => "#0563c1",
        _ => "#000000",
    }
}

/// Colour of a fill-like element (`a:solidFill`, `a:lnRef`, `a:fgClr` …).
fn dml_color(n: Node<'_, '_>) -> Option<String> {
    for c in n.children().filter(Node::is_element) {
        match local(c) {
            "srgbClr" => return c.attribute("val").and_then(|v| css_color(&format!("#{v}"))),
            "schemeClr" => return c.attribute("val").map(|v| scheme_color(v).to_string()),
            "prstClr" => return c.attribute("val").and_then(css_color),
            "sysClr" => {
                return c
                    .attribute("lastClr")
                    .and_then(|v| css_color(&format!("#{v}")))
                    .or_else(|| Some("#000000".into()));
            }
            "scrgbClr" | "hslClr" => return Some("#000000".into()),
            _ => {}
        }
    }
    None
}

fn style_ref(sp: Node<'_, '_>, name: &str) -> Option<String> {
    let style = kid(sp, "style")?;
    let r = kid(style, name)?;
    if r.attribute("idx").is_some_and(|i| i == "0") {
        return None;
    }
    dml_color(r)
}

fn dml_stroke(sp: Node<'_, '_>, sppr: Option<Node<'_, '_>>, scale: f64) -> Option<Stroke> {
    let ln = sppr.and_then(|p| kid(p, "ln"));
    let color = match ln {
        Some(l) if kid(l, "noFill").is_some() => return None,
        Some(l) => kid(l, "solidFill")
            .and_then(dml_color)
            .or_else(|| {
                kid(l, "gradFill")
                    .and_then(|g| g.descendants().find(|n| local(*n) == "gs"))
                    .and_then(dml_color)
            })
            .or_else(|| style_ref(sp, "lnRef"))
            .unwrap_or_else(|| "#000000".into()),
        None => style_ref(sp, "lnRef")?,
    };
    let width = ln
        .and_then(|l| l.attribute("w"))
        .map_or(9_525.0, |w| emu(Some(w)))
        / EMU_PER_PT
        * scale;
    let dash = ln
        .and_then(|l| kid(l, "prstDash"))
        .and_then(|p| p.attribute("val"))
        .and_then(|v| {
            Some(match v {
                "solid" => return None,
                "dot" | "sysDot" => vec![1.0, 2.0],
                "dash" | "sysDash" => vec![4.0, 3.0],
                "lgDash" => vec![8.0, 3.0],
                "dashDot" | "sysDashDot" | "lgDashDot" => vec![4.0, 2.0, 1.0, 2.0],
                _ => vec![4.0, 3.0],
            })
        });
    let end = |name: &str| {
        ln.and_then(|l| kid(l, name))
            .and_then(|e| e.attribute("type"))
            .is_some_and(|t| t != "none")
    };
    Some(Stroke {
        color,
        width: width.max(0.1),
        dash,
        arrow_start: end("headEnd"),
        arrow_end: end("tailEnd"),
    })
}

fn dml_fill(sp: Node<'_, '_>, sppr: Option<Node<'_, '_>>, partial: &mut bool) -> Option<String> {
    if let Some(p) = sppr {
        if kid(p, "noFill").is_some() {
            return None;
        }
        if let Some(f) = kid(p, "solidFill") {
            return dml_color(f);
        }
        if let Some(g) = kid(p, "gradFill") {
            return g.descendants().find(|n| local(*n) == "gs").and_then(dml_color);
        }
        if let Some(f) = kid(p, "pattFill") {
            return kid(f, "fgClr").and_then(dml_color);
        }
        if kid(p, "blipFill").is_some() {
            *partial = true;
            return None;
        }
    }
    style_ref(sp, "fillRef")
}

/// Preset geometry in a `w × h` box (local units), mapped through `m`; `(segments, closed)`.
fn preset(prst: &str, w: f64, h: f64, m: &Matrix) -> Option<(Vec<Seg>, bool)> {
    let p = |x: f64, y: f64| m.apply(Pt::new(x, y));
    let poly = |pts: &[(f64, f64)]| {
        let mut s: Vec<Seg> = pts
            .iter()
            .enumerate()
            .map(|(i, (x, y))| {
                if i == 0 {
                    Seg::M(p(*x, *y))
                } else {
                    Seg::L(p(*x, *y))
                }
            })
            .collect();
        s.push(Seg::Z);
        (s, true)
    };
    let ss = w.min(h);
    Some(match prst {
        "line" | "straightConnector1" => (vec![Seg::M(p(0.0, 0.0)), Seg::L(p(w, h))], false),
        "bentConnector2" => (
            vec![Seg::M(p(0.0, 0.0)), Seg::L(p(w, 0.0)), Seg::L(p(w, h))],
            false,
        ),
        "bentConnector3" => (
            vec![
                Seg::M(p(0.0, 0.0)),
                Seg::L(p(w / 2.0, 0.0)),
                Seg::L(p(w / 2.0, h)),
                Seg::L(p(w, h)),
            ],
            false,
        ),
        "curvedConnector3" => (
            vec![
                Seg::M(p(0.0, 0.0)),
                Seg::C(p(w / 2.0, 0.0), p(w / 2.0, h), p(w, h)),
            ],
            false,
        ),
        "rect" | "flowChartProcess" | "frame" => (rect_segs(0.0, 0.0, w, h, m), true),
        "ellipse" | "flowChartConnector" => (ellipse_segs(0.0, 0.0, w, h, m), true),
        "roundRect" => {
            let r = ss * 0.166_67;
            let mut segs = arc_segs(r, r, r, r, 180.0, 90.0, true, m);
            segs.extend(arc_segs(w - r, r, r, r, 270.0, 90.0, false, m));
            segs.extend(arc_segs(w - r, h - r, r, r, 0.0, 90.0, false, m));
            segs.extend(arc_segs(r, h - r, r, r, 90.0, 90.0, false, m));
            segs.push(Seg::Z);
            (segs, true)
        }
        "triangle" => poly(&[(w / 2.0, 0.0), (w, h), (0.0, h)]),
        "rtTriangle" => poly(&[(0.0, 0.0), (0.0, h), (w, h)]),
        "diamond" | "flowChartDecision" => {
            poly(&[(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)])
        }
        "parallelogram" => {
            let a = ss * 0.25;
            poly(&[(a, 0.0), (w, 0.0), (w - a, h), (0.0, h)])
        }
        "trapezoid" => {
            let a = ss * 0.25;
            poly(&[(a, 0.0), (w - a, 0.0), (w, h), (0.0, h)])
        }
        "hexagon" => {
            let a = ss * 0.25;
            poly(&[
                (a, 0.0),
                (w - a, 0.0),
                (w, h / 2.0),
                (w - a, h),
                (a, h),
                (0.0, h / 2.0),
            ])
        }
        "pentagon" => poly(&[
            (w / 2.0, 0.0),
            (w, h * 0.382),
            (w * 0.809, h),
            (w * 0.191, h),
            (0.0, h * 0.382),
        ]),
        "octagon" => {
            let a = ss * 0.29;
            poly(&[
                (a, 0.0),
                (w - a, 0.0),
                (w, a),
                (w, h - a),
                (w - a, h),
                (a, h),
                (0.0, h - a),
                (0.0, a),
            ])
        }
        "plus" => {
            let a = ss * 0.25;
            poly(&[
                (a, 0.0),
                (w - a, 0.0),
                (w - a, a),
                (w, a),
                (w, h - a),
                (w - a, h - a),
                (w - a, h),
                (a, h),
                (a, h - a),
                (0.0, h - a),
                (0.0, a),
                (a, a),
            ])
        }
        "rightArrow" => poly(&[
            (0.0, h * 0.25),
            (w - h / 2.0, h * 0.25),
            (w - h / 2.0, 0.0),
            (w, h / 2.0),
            (w - h / 2.0, h),
            (w - h / 2.0, h * 0.75),
            (0.0, h * 0.75),
        ]),
        _ => return None,
    })
}

/// `a:custGeom` paths in a `w × h` box mapped through `m`; each path keeps its own fill/stroke switches.
fn cust_geom(
    g: Node<'_, '_>,
    w: f64,
    h: f64,
    m: &Matrix,
    partial: &mut bool,
) -> Vec<(Vec<Seg>, bool, bool, bool)> {
    let mut out = Vec::new();
    let Some(list) = kid(g, "pathLst") else { return out };
    for path in list.children().filter(|c| c.is_element() && local(*c) == "path") {
        let pw = emu(path.attribute("w"));
        let ph = emu(path.attribute("h"));
        let sx = if pw > 0.0 { w / pw } else { 1.0 };
        let sy = if ph > 0.0 { h / ph } else { 1.0 };
        let lm = m.then_after(&Matrix::scale(sx, sy));
        let mut segs = Vec::new();
        let mut cur = Pt::new(0.0, 0.0);
        let pts = |n: Node<'_, '_>| -> Vec<Pt> {
            n.children()
                .filter(|c| c.is_element() && local(*c) == "pt")
                .map(|c| Pt::new(emu(c.attribute("x")), emu(c.attribute("y"))))
                .collect()
        };
        for cmd in path.children().filter(Node::is_element) {
            let p = pts(cmd);
            match local(cmd) {
                "moveTo" if !p.is_empty() => {
                    cur = p[0];
                    segs.push(Seg::M(lm.apply(cur)));
                }
                "lnTo" if !p.is_empty() => {
                    cur = p[0];
                    segs.push(Seg::L(lm.apply(cur)));
                }
                "cubicBezTo" if p.len() >= 3 => {
                    segs.push(Seg::C(lm.apply(p[0]), lm.apply(p[1]), lm.apply(p[2])));
                    cur = p[2];
                }
                "quadBezTo" if p.len() >= 2 => {
                    let c1 = Pt::new(
                        cur.x + 2.0 / 3.0 * (p[0].x - cur.x),
                        cur.y + 2.0 / 3.0 * (p[0].y - cur.y),
                    );
                    let c2 = Pt::new(
                        p[1].x + 2.0 / 3.0 * (p[0].x - p[1].x),
                        p[1].y + 2.0 / 3.0 * (p[0].y - p[1].y),
                    );
                    segs.push(Seg::C(lm.apply(c1), lm.apply(c2), lm.apply(p[1])));
                    cur = p[1];
                }
                "arcTo" => {
                    let wr = emu(cmd.attribute("wR"));
                    let hr = emu(cmd.attribute("hR"));
                    let st = emu(cmd.attribute("stAng")) / 60_000.0;
                    let sw = emu(cmd.attribute("swAng")) / 60_000.0;
                    let (s, c) = st.to_radians().sin_cos();
                    let (cx, cy) = (cur.x - wr * c, cur.y - hr * s);
                    if wr > 0.0 && hr > 0.0 {
                        segs.extend(arc_segs(cx, cy, wr, hr, st, sw, false, &lm));
                        let e = (st + sw).to_radians();
                        cur = Pt::new(cx + wr * e.cos(), cy + hr * e.sin());
                    }
                }
                "close" => segs.push(Seg::Z),
                _ => *partial = true,
            }
        }
        let fill = path.attribute("fill") != Some("none");
        let stroke = on(path.attribute("stroke"), true);
        let closed = segs.iter().any(|s| matches!(s, Seg::Z));
        out.push((segs, closed, fill, stroke));
    }
    out
}

/// One DrawingML shape (`wps:wsp`), picture (`pic:pic`) or group, placed through `parent` (its space → points).
fn dml_node(n: Node<'_, '_>, parent: &Matrix, d: &mut Drawing, images: &mut ImageResolver<'_>) {
    match local(n) {
        "wsp" => dml_shape(n, parent, d, None),
        "wgp" | "grpSp" => {
            let gp = kid(n, "grpSpPr");
            let x = xfrm(gp.and_then(|p| kid(p, "xfrm")));
            let m = match &x {
                Some(x) => {
                    let ch_off = x.ch_off.unwrap_or(x.off);
                    let ch_ext = x.ch_ext.unwrap_or(x.ext);
                    let sx = if ch_ext.x.abs() > 1e-9 {
                        x.ext.x / ch_ext.x
                    } else {
                        1.0
                    };
                    let sy = if ch_ext.y.abs() > 1e-9 {
                        x.ext.y / ch_ext.y
                    } else {
                        1.0
                    };
                    parent
                        .then_after(&place(x))
                        .then_after(&Matrix::scale(sx, sy))
                        .then_after(&Matrix::translate(-ch_off.x, -ch_off.y))
                }
                None => *parent,
            };
            for c in n.children().filter(Node::is_element) {
                dml_node(c, &m, d, images);
            }
        }
        "pic" => {
            let x = xfrm(kid(n, "spPr").and_then(|p| kid(p, "xfrm")));
            let rid = n
                .descendants()
                .find(|b| is(*b, Ns::A, "blip"))
                .and_then(|b| attr(b, Ns::R, "embed"));
            match (x, rid.and_then(&mut *images)) {
                (Some(x), Some(href)) => {
                    let m = parent.then_after(&place(&x));
                    let a = m.apply(Pt::new(0.0, 0.0));
                    let b = m.apply(Pt::new(x.ext.x, x.ext.y));
                    d.elems.push(Elem::Image {
                        x: a.x.min(b.x),
                        y: a.y.min(b.y),
                        w: (b.x - a.x).abs(),
                        h: (b.y - a.y).abs(),
                        href,
                    });
                }
                _ => d.partial = true,
            }
        }
        // drawing canvas background/frame
        "bg" | "whole" | "nvGrpSpPr" | "grpSpPr" | "cNvPr" | "cNvGrpSpPr" | "nvSpPr" | "extLst" => {}
        "graphicFrame" | "contentPart" => d.partial = true,
        _ => {}
    }
}

/// `frame`: the extent of the drawing frame, used by a top-level shape that has no `a:xfrm` of its own.
fn dml_shape(sp: Node<'_, '_>, parent: &Matrix, d: &mut Drawing, frame: Option<Pt>) {
    let sppr = kid(sp, "spPr");
    let Some(x) = xfrm(sppr.and_then(|p| kid(p, "xfrm"))).or_else(|| {
        frame.map(|ext| Xfrm {
            off: Pt::new(0.0, 0.0),
            ext,
            rot: 0.0,
            flip_h: false,
            flip_v: false,
            ch_off: None,
            ch_ext: None,
        })
    }) else {
        d.partial = true;
        return;
    };
    let m = parent.then_after(&place(&x));
    let scale = m.mean_scale() * EMU_PER_PT;
    let (w, h) = (x.ext.x, x.ext.y);
    let mut partial = false;
    let stroke = dml_stroke(sp, sppr, scale);
    let fill = dml_fill(sp, sppr, &mut partial);
    if let Some(g) = sppr.and_then(|p| kid(p, "prstGeom")) {
        let prst = g.attribute("prst").unwrap_or("rect");
        match preset(prst, w, h, &m) {
            Some((segs, closed)) => push_shape(d, segs, stroke, if closed { fill } else { None }),
            None => partial = true,
        }
    } else if let Some(g) = sppr.and_then(|p| kid(p, "custGeom")) {
        for (segs, closed, f, s) in cust_geom(g, w, h, &m, &mut partial) {
            push_shape(
                d,
                segs,
                if s { stroke.clone() } else { None },
                if closed && f { fill.clone() } else { None },
            );
        }
    }
    if let Some(content) = kid(sp, "txbx").and_then(|t| descendant(t, Ns::W, "txbxContent")) {
        let (lines, size, bold, anchor) = textbox_lines(content);
        if !lines.is_empty() {
            let body = kid(sp, "bodyPr");
            let ins = |k: &str, default: f64| {
                body.and_then(|b| b.attribute(k))
                    .map_or(default, |v| emu(Some(v)))
            };
            let (l, r) = (ins("lIns", 91_440.0), ins("rIns", 91_440.0));
            let t = ins("tIns", 45_720.0);
            let b = ins("bIns", 45_720.0);
            // text sizes are points; the box is in EMU-scaled local units
            let block = lines.len() as f64 * size * 1.2 / m.mean_scale().max(1e-9);
            let top = match body.and_then(|b| b.attribute("anchor")) {
                Some("ctr") => (h - block) / 2.0,
                Some("b") => h - b - block,
                _ => t,
            };
            place_text(
                &mut d.elems,
                &lines,
                size,
                bold,
                anchor,
                &m,
                l,
                w - r,
                top,
                "#000000",
            );
        }
    }
    d.partial |= partial;
}

/// A `w:drawing` that is not a plain picture: shapes, groups, canvases. Charts, SmartArt and ink are `partial`
/// with nothing drawn.
pub(crate) fn from_drawingml(drawing: Node<'_, '_>, images: &mut ImageResolver<'_>) -> Drawing {
    let mut d = Drawing::default();
    let Some(frame) = drawing
        .children()
        .find(|c| is(*c, Ns::Wp, "inline") || is(*c, Ns::Wp, "anchor"))
    else {
        return d;
    };
    d.inline = is(frame, Ns::Wp, "inline");
    let pos = |axis: &str| {
        child(frame, Ns::Wp, axis)
            .and_then(|p| child(p, Ns::Wp, "posOffset"))
            .and_then(|o| o.text())
            .and_then(|t| t.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let ext = child(frame, Ns::Wp, "extent");
    let (fw, fh) = (
        emu(ext.and_then(|e| e.attribute("cx"))),
        emu(ext.and_then(|e| e.attribute("cy"))),
    );
    let (fx, fy) = if d.inline {
        (0.0, 0.0)
    } else {
        (pos("positionH"), pos("positionV"))
    };
    // Frame space is EMU from the frame's top-left corner; points out.
    let frame_m = Matrix::scale(1.0 / EMU_PER_PT, 1.0 / EMU_PER_PT).then_after(&Matrix::translate(fx, fy));
    let Some(data) = drawing.descendants().find(|n| local(*n) == "graphicData") else {
        return d;
    };
    for c in data.children().filter(Node::is_element) {
        match local(c) {
            "wsp" => {
                // A top-level shape fills the frame; its own offset is 0 (or relative to the anchor already).
                let mut shape_m = frame_m;
                if let Some(x) = xfrm(kid(c, "spPr").and_then(|p| kid(p, "xfrm"))) {
                    shape_m = frame_m.then_after(&Matrix::translate(-x.off.x, -x.off.y));
                }
                dml_shape(c, &shape_m, &mut d, Some(Pt::new(fw, fh)));
            }
            "wgp" => {
                // The group's own offset is replaced by the frame position.
                let mut m = frame_m;
                if let Some(x) = xfrm(kid(c, "grpSpPr").and_then(|p| kid(p, "xfrm"))) {
                    m = frame_m.then_after(&Matrix::translate(-x.off.x, -x.off.y));
                }
                dml_node(c, &m, &mut d, images);
            }
            "wpc" => {
                for k in c.children().filter(Node::is_element) {
                    dml_node(k, &frame_m, &mut d, images);
                }
                if fw > 0.0 && fh > 0.0 && d.elems.is_empty() {
                    d.partial = true;
                }
            }
            "pic" => {}
            _ => d.partial = true,
        }
    }
    let _ = (fw, fh);
    d
}

/// Whether a drawing scene has anything visible at all.
pub(crate) fn is_empty(d: &Drawing) -> bool {
    bbox(&d.elems).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vml_path_language() {
        let (segs, nf, ns) = vml_path("m0,0l100,0,100,100xe", &Matrix::IDENTITY).unwrap();
        assert_eq!(segs.len(), 4);
        assert!(!nf && !ns);
        let (segs, _, _) = vml_path("m,l21600,21600e", &Matrix::IDENTITY).unwrap();
        assert_eq!(
            segs,
            vec![Seg::M(Pt::new(0.0, 0.0)), Seg::L(Pt::new(21600.0, 21600.0))]
        );
        assert!(vml_path("m@0,l21600,21600e", &Matrix::IDENTITY).is_none());
        assert_eq!(css_color("#4f81bd [3204]").as_deref(), Some("#4f81bd"));
        assert_eq!(css_color("#f00").as_deref(), Some("#ff0000"));
        assert_eq!(vml_len("1in", 1.0), Some(72.0));
    }
}
