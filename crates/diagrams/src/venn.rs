//! D. Halmazábrák (Venn-diagramok) with print-friendly diagonal hatching built from clipped lines.

use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

use crate::geom::{P, Rect, clip_segment, p};
use crate::num::c;
use crate::svg::{Anchor, LABEL, MAIN, Stroke, Svg, plain, text_rect};
use crate::{DiagramError, RenderedDiagram, VennLayout, VennRegion, VennSpec};

const HATCH_SPACING: f64 = 6.0;
const SET_SIZE: f64 = 17.0;

pub struct Layout {
    pub circles: Vec<(P, f64)>,
    pub rect: Rect,
    /// Outward direction (screen angle) for each set label.
    pub label_angle: Vec<f64>,
    /// Elementary regions (circle masks) that exist in this arrangement, in canonical order.
    pub masks: Vec<u8>,
}

fn sorted_masks(mut v: Vec<u8>) -> Vec<u8> {
    v.sort_by_key(|m| (m.count_ones(), *m));
    v
}

/// Circle arrangement. `Nested` is the chain B ⊂ A (C ⊂ B ⊂ A); `Disjoint` keeps the circles apart.
pub fn layout_for(n: u8, kind: VennLayout) -> Layout {
    let all = sorted_masks((1..(1u8 << n)).collect());
    match (kind, n) {
        (VennLayout::Nested, 2) => {
            return Layout {
                circles: vec![(p(0.0, 0.0), 96.0), (p(30.0, 0.0), 50.0)],
                rect: Rect {
                    x0: -170.0,
                    y0: -112.0,
                    x1: 170.0,
                    y1: 112.0,
                },
                label_angle: vec![-0.75 * PI, -0.5 * PI],
                masks: vec![0b01, 0b11],
            };
        }
        (VennLayout::Nested, _) => {
            return Layout {
                circles: vec![(p(0.0, 10.0), 130.0), (p(0.0, 40.0), 80.0), (p(0.0, 82.0), 34.0)],
                rect: Rect {
                    x0: -172.0,
                    y0: -140.0,
                    x1: 172.0,
                    y1: 160.0,
                },
                label_angle: vec![-0.75 * PI, -0.5 * PI, -0.5 * PI],
                masks: vec![0b001, 0b011, 0b111],
            };
        }
        (VennLayout::Disjoint, 2) => {
            return Layout {
                circles: vec![(p(-75.0, 0.0), 60.0), (p(75.0, 0.0), 60.0)],
                rect: Rect {
                    x0: -170.0,
                    y0: -112.0,
                    x1: 170.0,
                    y1: 112.0,
                },
                label_angle: vec![-0.5 * PI, -0.5 * PI],
                masks: vec![0b01, 0b10],
            };
        }
        (VennLayout::Disjoint, _) => {
            return Layout {
                circles: vec![
                    (p(-85.0, -50.0), 60.0),
                    (p(85.0, -50.0), 60.0),
                    (p(0.0, 65.0), 60.0),
                ],
                rect: Rect {
                    x0: -172.0,
                    y0: -140.0,
                    x1: 172.0,
                    y1: 160.0,
                },
                label_angle: vec![-0.5 * PI, -0.5 * PI, 0.5 * PI],
                masks: vec![0b001, 0b010, 0b100],
            };
        }
        _ => {}
    }
    let mut l = standard_layout(n);
    l.masks = all;
    l
}

fn standard_layout(n: u8) -> Layout {
    if n == 2 {
        Layout {
            circles: vec![(p(-45.0, 0.0), 80.0), (p(45.0, 0.0), 80.0)],
            rect: Rect {
                x0: -170.0,
                y0: -112.0,
                x1: 170.0,
                y1: 112.0,
            },
            label_angle: vec![-0.75 * PI, -0.25 * PI],
            masks: Vec::new(),
        }
    } else {
        Layout {
            circles: vec![
                (p(-45.0, -28.0), 78.0),
                (p(45.0, -28.0), 78.0),
                (p(0.0, 50.0), 78.0),
            ],
            rect: Rect {
                x0: -172.0,
                y0: -140.0,
                x1: 172.0,
                y1: 160.0,
            },
            label_angle: vec![-0.75 * PI, -0.25 * PI, 0.5 * PI],
            masks: Vec::new(),
        }
    }
}

fn mask_at(l: &Layout, q: P) -> u8 {
    l.circles.iter().enumerate().fold(
        0u8,
        |m, (i, (ctr, r))| if q.dist(*ctr) < *r { m | (1 << i) } else { m },
    )
}

pub fn region_id(mask: u8, n: u8) -> String {
    if mask == 0 {
        return "out".to_owned();
    }
    (0..n)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| char::from(b'a' + i))
        .collect()
}

fn parse_region(id: &str, n: u8) -> Option<u8> {
    let id = id.trim().to_lowercase();
    if id == "out" {
        return Some(0);
    }
    let mut m = 0u8;
    for ch in id.chars() {
        let i = (ch as u32).checked_sub('a' as u32)?;
        if i >= u32::from(n) {
            return None;
        }
        m |= 1 << i;
    }
    (m != 0).then_some(m)
}

/// Region ids in canonical order (`a`, `b`, `ab`, `c`, …, then `out` when there is a universe).
fn region_masks(l: &Layout, universe: bool) -> Vec<u8> {
    let mut v = l.masks.clone();
    if universe {
        v.push(0);
    }
    v
}

struct Arc {
    circle: usize,
    from: usize,
    to: usize,
    a0: f64,
    a1: f64,
    others: u8,
}

/// Exact region boundaries as SVG paths (circle arcs; holes wound opposite to outer boundaries).
fn region_paths(l: &Layout, n: u8, universe: bool) -> Vec<VennRegion> {
    let mut pts: Vec<P> = Vec::new();
    let mut on: Vec<Vec<(f64, usize)>> = vec![Vec::new(); l.circles.len()];
    for i in 0..l.circles.len() {
        for j in i + 1..l.circles.len() {
            let ((ci, ri), (cj, rj)) = (l.circles[i], l.circles[j]);
            let d = ci.dist(cj);
            if d >= ri + rj || d <= (ri - rj).abs() || d < 1e-9 {
                continue;
            }
            let a = (ri * ri - rj * rj + d * d) / (2.0 * d);
            let hgt = (ri * ri - a * a).max(0.0).sqrt();
            let u = (cj - ci).norm();
            let base = ci + u * a;
            for q in [base + u.perp() * hgt, base - u.perp() * hgt] {
                let id = pts.len();
                pts.push(q);
                on[i].push(((q - ci).angle(), id));
                on[j].push(((q - cj).angle(), id));
            }
        }
    }
    for (i, list) in on.iter_mut().enumerate() {
        if list.len() < 2 {
            let (ctr, r) = l.circles[i];
            for a in [0.0, PI] {
                list.push((a, pts.len()));
                pts.push(ctr + P::polar(a) * r);
            }
        }
        list.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    let mut arcs = Vec::new();
    for (i, list) in on.iter().enumerate() {
        let (ctr, r) = l.circles[i];
        for k in 0..list.len() {
            let (a0, from) = list[k];
            let (mut a1, to) = list[(k + 1) % list.len()];
            if a1 <= a0 {
                a1 += TAU;
            }
            let mid = ctr + P::polar((a0 + a1) / 2.0) * r;
            let others = mask_at(l, mid) & !(1 << i);
            arcs.push(Arc {
                circle: i,
                from,
                to,
                a0,
                a1,
                others,
            });
        }
    }
    let mut out = Vec::new();
    for mask in region_masks(l, universe) {
        // Directed arcs (from, to, arc index, forward) keeping the region on the same side.
        let mut directed: Vec<(usize, usize, usize, bool)> = Vec::new();
        for (k, a) in arcs.iter().enumerate() {
            let bit = 1u8 << a.circle;
            if mask & bit != 0 && a.others == mask & !bit {
                directed.push((a.from, a.to, k, true));
            } else if mask & bit == 0 && a.others == mask {
                directed.push((a.to, a.from, k, false));
            }
        }
        let mut d = String::new();
        if mask == 0 {
            let r = l.rect;
            let _ = write!(
                d,
                "M{},{} L{},{} L{},{} L{},{} Z ",
                c(r.x0),
                c(r.y0),
                c(r.x1),
                c(r.y0),
                c(r.x1),
                c(r.y1),
                c(r.x0),
                c(r.y1)
            );
        }
        let mut used = vec![false; directed.len()];
        while let Some(start) = used.iter().position(|u| !u) {
            let first = directed[start].0;
            let _ = write!(d, "M{},{}", c(pts[first].x), c(pts[first].y));
            let mut cur = start;
            for _ in 0..=directed.len() {
                used[cur] = true;
                let (_, to, k, fwd) = directed[cur];
                let a = &arcs[k];
                let r = l.circles[a.circle].1;
                let large = u8::from(a.a1 - a.a0 > PI);
                let _ = write!(
                    d,
                    " A{},{} 0 {large} {} {},{}",
                    c(r),
                    c(r),
                    u8::from(fwd),
                    c(pts[to].x),
                    c(pts[to].y)
                );
                if to == first {
                    break;
                }
                match (0..directed.len()).find(|&j| !used[j] && directed[j].0 == to) {
                    Some(j) => cur = j,
                    None => break,
                }
            }
            d.push_str(" Z ");
        }
        out.push(VennRegion {
            id: region_id(mask, n),
            path: d.trim_end().to_owned(),
        });
    }
    out
}

/// Bounding box and most interior point (pole of inaccessibility) of an elementary region, by grid sampling.
fn region_geometry(l: &Layout, mask: u8) -> Option<(Rect, P)> {
    let r = l.rect;
    let step = 2.0;
    let mut bb = Rect::empty();
    let mut best: Option<(f64, P)> = None;
    let nx = (r.w() / step) as i32;
    let ny = (r.h() / step) as i32;
    for iy in 0..=ny {
        for ix in 0..=nx {
            let q = p(r.x0 + f64::from(ix) * step, r.y0 + f64::from(iy) * step);
            if mask_at(l, q) != mask {
                continue;
            }
            bb.include(q);
            let mut dist = (q.x - r.x0).min(r.x1 - q.x).min(q.y - r.y0).min(r.y1 - q.y);
            for (ctr, rad) in &l.circles {
                dist = dist.min((q.dist(*ctr) - rad).abs());
            }
            if best.is_none_or(|(b, _)| dist > b + 1e-9) {
                best = Some((dist, q));
            }
        }
    }
    best.map(|(_, q)| (bb.inflate(step), q))
}

/// Width of the horizontal run of region `mask` through `q` (grid scan, 2 px steps).
fn chord_width(l: &Layout, mask: u8, q: P) -> f64 {
    let step = 2.0;
    let run = |dir: f64| {
        let mut n = 0.0;
        while n < l.rect.w() && mask_at(l, p(q.x + dir * (n + step), q.y)) == mask {
            n += step;
        }
        n
    };
    run(-1.0) + run(1.0)
}

/// Region text size: `LABEL`, shrunk (down to 8) when the text is wider than the room it has.
fn fitted_size(text: &str, avail: f64) -> f64 {
    let mut size = LABEL;
    while size > 8.0 && text_rect(p(0.0, 0.0), text, size, Anchor::Middle).w() > avail - 4.0 {
        size -= 0.5;
    }
    size
}

fn fnv(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

fn hatch_path(area: &Rect) -> String {
    let lo = ((area.x0 + area.y0) / HATCH_SPACING).floor() as i64;
    let hi = ((area.x1 + area.y1) / HATCH_SPACING).ceil() as i64;
    let mut d = String::new();
    for k in lo..=hi {
        let s = k as f64 * HATCH_SPACING;
        // Line x + y = s (screen "/" direction).
        let a = p(s - area.y1 - 10.0, area.y1 + 10.0);
        let b = p(s - area.y0 + 10.0, area.y0 - 10.0);
        if let Some((ca, cb)) = clip_segment(a, b, area) {
            let _ = write!(d, "M{},{} L{},{} ", c(ca.x), c(ca.y), c(cb.x), c(cb.y));
        }
    }
    d.trim_end().to_owned()
}

fn set_labels(spec: &VennSpec) -> Vec<String> {
    (0..spec.set_count as usize)
        .map(|i| {
            spec.set_labels
                .get(i)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| ["A", "B", "C"][i].to_owned())
        })
        .collect()
}

fn universe_label(spec: &VennSpec) -> String {
    let u = spec.universe_label.trim();
    if u.is_empty() {
        "H".to_owned()
    } else {
        u.to_owned()
    }
}

/// Set notation for a region, e.g. `(A ∩ B) ∖ C`.
fn notation(mask: u8, names: &[String], universe: &str) -> String {
    let inside: Vec<&str> = (0..names.len())
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| names[i].as_str())
        .collect();
    let outside: Vec<&str> = (0..names.len())
        .filter(|i| mask & (1 << i) == 0)
        .map(|i| names[i].as_str())
        .collect();
    let group = |v: &[&str], op: &str| {
        if v.len() > 1 {
            format!("({})", v.join(op))
        } else {
            v.join(op)
        }
    };
    if mask == 0 {
        return format!("{universe} ∖ {}", group(&outside, " ∪ "));
    }
    if outside.is_empty() {
        inside.join(" ∩ ")
    } else {
        format!("{} ∖ {}", group(&inside, " ∩ "), group(&outside, " ∪ "))
    }
}

fn validate(spec: &VennSpec) -> Result<(), DiagramError> {
    if spec.set_count == 2 || spec.set_count == 3 {
        Ok(())
    } else {
        Err(DiagramError::InvalidCount)
    }
}

pub fn regions(spec: &VennSpec) -> Vec<VennRegion> {
    if validate(spec).is_err() {
        return Vec::new();
    }
    region_paths(
        &layout_for(spec.set_count, spec.layout),
        spec.set_count,
        spec.universe,
    )
}

pub fn render(spec: &VennSpec) -> Result<RenderedDiagram, DiagramError> {
    validate(spec)?;
    let n = spec.set_count;
    let l = layout_for(n, spec.layout);
    let names = set_labels(spec);
    let uni = universe_label(spec);
    let prefix = format!("hm{:08x}", fnv(&serde_json::to_string(spec).unwrap_or_default()));
    let mut svg = Svg::new();

    let mut shaded: Vec<u8> = spec.shaded.iter().filter_map(|id| parse_region(id, n)).collect();
    shaded.retain(|m| (*m != 0 && l.masks.contains(m)) || (*m == 0 && spec.universe));
    shaded.sort_by_key(|m| (m.count_ones(), *m));
    shaded.dedup();

    // Clip paths: inside circle i, and inside the universe but outside circle i (even-odd).
    if !shaded.is_empty() {
        let r = l.rect;
        let mut defs = String::new();
        for (i, (ctr, rad)) in l.circles.iter().enumerate() {
            let _ = writeln!(
                defs,
                r##"<clipPath id="{prefix}-in{i}"><circle cx="{}" cy="{}" r="{}" fill="#000" stroke="none" stroke-width="0"/></clipPath>"##,
                c(ctr.x),
                c(ctr.y),
                c(*rad)
            );
            let _ = writeln!(
                defs,
                r##"<clipPath id="{prefix}-out{i}"><path clip-rule="evenodd" fill="#000" stroke="none" stroke-width="0" d="M{},{} L{},{} L{},{} L{},{} Z M{},{} A{},{} 0 1 0 {},{} A{},{} 0 1 0 {},{} Z"/></clipPath>"##,
                c(r.x0),
                c(r.y0),
                c(r.x1),
                c(r.y0),
                c(r.x1),
                c(r.y1),
                c(r.x0),
                c(r.y1),
                c(ctr.x - rad),
                c(ctr.y),
                c(*rad),
                c(*rad),
                c(ctr.x + rad),
                c(ctr.y),
                c(*rad),
                c(*rad),
                c(ctr.x - rad),
                c(ctr.y)
            );
        }
        svg.defs(&defs);
    }

    let hatch = Stroke::solid(0.8);
    for &mask in &shaded {
        let Some((bb, _)) = region_geometry(&l, mask) else {
            continue;
        };
        let mut open = String::new();
        let mut close = String::new();
        for i in 0..n {
            let kind = if mask & (1 << i) != 0 { "in" } else { "out" };
            let _ = write!(open, r#"<g clip-path="url(#{prefix}-{kind}{i})">"#);
            close.push_str("</g>");
        }
        svg.raw(&open);
        svg.raw("\n");
        let d = hatch_path(&bb);
        if !d.is_empty() {
            svg.path(&d, &[p(bb.x0, bb.y0), p(bb.x1, bb.y1)], &hatch, "none");
        }
        svg.raw(&close);
        svg.raw("\n");
    }

    let out_shaded = shaded.contains(&0);
    for (ctr, r) in &l.circles {
        svg.circle(*ctr, *r, &MAIN, "none");
    }
    if spec.universe {
        svg.rect(&l.rect, &MAIN, "none");
        let pos = p(l.rect.x0 + 9.0, l.rect.y0 + 21.0);
        if out_shaded {
            svg.knockout(&text_rect(pos, &uni, SET_SIZE, Anchor::Start).inflate(2.0));
        }
        svg.text(pos, &uni, SET_SIZE, Anchor::Start);
    }
    for (i, name) in names.iter().enumerate() {
        let (ctr, r) = l.circles[i];
        let dir = P::polar(l.label_angle[i]);
        let gap = if spec.boxed_names { 9.0 } else { 4.0 };
        let center = crate::svg::label_center(ctr + dir * r, dir, gap, name, SET_SIZE);
        let pos = crate::svg::baseline_for_center(center, SET_SIZE);
        if spec.boxed_names {
            let bx = text_rect(pos, name, SET_SIZE, Anchor::Middle).inflate(4.0);
            svg.rect(&bx, &Stroke::solid(1.2), "#fff");
        } else if out_shaded || shaded.contains(&mask_at(&l, center)) {
            svg.knockout(&text_rect(pos, name, SET_SIZE, Anchor::Middle).inflate(2.0));
        }
        svg.text(pos, name, SET_SIZE, Anchor::Middle);
    }

    for (id, text) in &spec.region_texts {
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let Some(mask) = parse_region(id, n) else { continue };
        let (center, avail) = if mask == 0 {
            if !spec.universe {
                continue;
            }
            (p(l.rect.x1 - 10.0, l.rect.y1 - 10.0), l.rect.w() - 20.0)
        } else {
            match region_geometry(&l, mask) {
                Some((_, q)) => (q, chord_width(&l, mask, q)),
                None => continue,
            }
        };
        let size = fitted_size(text, avail);
        let pos = if mask == 0 {
            center
        } else {
            crate::svg::baseline_for_center(center, size)
        };
        let anchor = if mask == 0 { Anchor::End } else { Anchor::Middle };
        if shaded.contains(&mask) {
            svg.knockout(&text_rect(pos, text, size, anchor).inflate(2.0));
        }
        svg.text(pos, text, size, anchor);
    }

    let names_plain: Vec<String> = names.iter().map(|s| plain(s)).collect();
    let mut alt = format!(
        "Halmazábra {} halmazzal ({})",
        if n == 2 { "két" } else { "három" },
        names_plain.join(", ")
    );
    match spec.layout {
        VennLayout::Standard => {}
        VennLayout::Nested => {
            let chain: Vec<&str> = names_plain.iter().rev().map(String::as_str).collect();
            alt.push_str(&format!(", egymásba ágyazva: {}", chain.join(" ⊂ ")));
        }
        VennLayout::Disjoint => alt.push_str(", közös elem nélküli halmazok"),
    }
    if !shaded.is_empty() {
        let parts: Vec<String> = shaded
            .iter()
            .map(|m| notation(*m, &names_plain, &plain(&uni)))
            .collect();
        alt.push_str(", satírozva: ");
        alt.push_str(&parts.join("; "));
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
    fn region_ids_roundtrip() {
        assert_eq!(region_id(0b011, 3), "ab");
        assert_eq!(parse_region("ab", 3), Some(0b011));
        assert_eq!(parse_region("c", 2), None);
        assert_eq!(parse_region("out", 2), Some(0));
    }

    #[test]
    fn every_region_has_geometry_and_a_closed_path() {
        for n in [2u8, 3] {
            let l = layout_for(n, VennLayout::Standard);
            for r in region_paths(&l, n, true) {
                assert!(
                    r.path.starts_with('M') && r.path.ends_with('Z'),
                    "{}: {}",
                    r.id,
                    r.path
                );
                let mask = parse_region(&r.id, n).unwrap();
                assert!(region_geometry(&l, mask).is_some(), "{}", r.id);
            }
        }
    }

    #[test]
    fn notation_hu() {
        let names: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        assert_eq!(notation(0b011, &names, "H"), "(A ∩ B) ∖ C");
        assert_eq!(notation(0b001, &names, "H"), "A ∖ (B ∪ C)");
        assert_eq!(notation(0, &names[..2], "H"), "H ∖ (A ∪ B)");
    }
}
