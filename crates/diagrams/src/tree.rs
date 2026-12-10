//! I. Valószínűségi fa (probability tree): levels of branches with edge probabilities, outcome labels at the leaves
//! and an optional product column ("P(FF) = 0,09"). Left-to-right or top-down.
//!
//! Physical sizing like the graph kind (ADR-021 §5): laid out in px at 96 dpi for `RenderOpts::print_width_mm`
//! (default 100 mm), so labels print at ≈ 10 pt. A tree that is naturally wider (many leaves top-down, long labels)
//! keeps its label size and is scaled down by the exporter. Edge labels are free text; a decimal point between
//! digits is printed as a comma. Products are exact (rational arithmetic), never floating point.

use crate::draw::LabelPlacer;
use crate::geom::{P, Rect, p};
use crate::num::c;
use crate::svg::{Anchor, Stroke, Svg, baseline_for_center, plain, text_metrics};
use crate::{
    DiagramError, HitKind, HitRegion, RenderOpts, RenderedDiagram, TreeNode, TreeOrientation, TreeSpec,
};

const PX_MM: f64 = 96.0 / 25.4;
const DEFAULT_WIDTH_MM: f64 = 100.0;
const MAX_DEPTH: usize = 4;
const MAX_BRANCHES: usize = 6;
const MAX_LEAVES: usize = 64;
const MAX_LABEL: usize = 40;
const MAX_PROB: usize = 16;
const LABEL: f64 = 13.3;
const SMALL: f64 = 11.5;
/// Distance between neighbouring leaves left-to-right.
const ROW: f64 = 30.0;
/// Distance between levels top-down.
const LEVEL: f64 = 52.0;
const DOT: f64 = 2.5;

/// Limits: 1–6 branches under the start, at most 6 under any node, 1–4 levels, at most 64 leaves, bounded text.
pub fn validate(spec: &TreeSpec) -> Result<(), DiagramError> {
    if spec.branches.is_empty() || spec.branches.len() > MAX_BRANCHES || spec.root.chars().count() > MAX_LABEL
    {
        return Err(DiagramError::InvalidCount);
    }
    let mut leaves = 0;
    check(&spec.branches, 1, &mut leaves)?;
    if leaves > MAX_LEAVES {
        return Err(DiagramError::InvalidCount);
    }
    Ok(())
}

fn check(list: &[TreeNode], depth: usize, leaves: &mut usize) -> Result<(), DiagramError> {
    if depth > MAX_DEPTH || list.len() > MAX_BRANCHES {
        return Err(DiagramError::InvalidCount);
    }
    for n in list {
        if n.label.chars().count() > MAX_LABEL
            || n.prob.chars().count() > MAX_PROB
            || n.result.chars().count() > MAX_LABEL
        {
            return Err(DiagramError::InvalidData);
        }
        if n.children.is_empty() {
            *leaves += 1;
            if *leaves > MAX_LEAVES {
                return Err(DiagramError::InvalidCount);
            }
        } else {
            check(&n.children, depth + 1, leaves)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- flat model

struct Flat<'a> {
    label: String,
    prob: String,
    result: &'a str,
    parent: usize,
    depth: usize,
    kids: Vec<usize>,
    /// Child indices from the root (`[0, 1]`), the hit-region id.
    path: Vec<usize>,
}

/// Nodes in depth-first order; index 0 is the (virtual) start.
fn flatten(spec: &TreeSpec) -> Vec<Flat<'_>> {
    fn walk<'a>(list: &'a [TreeNode], parent: usize, depth: usize, out: &mut Vec<Flat<'a>>) {
        for (i, n) in list.iter().enumerate() {
            let idx = out.len();
            let mut path = out[parent].path.clone();
            path.push(i);
            out.push(Flat {
                label: hu_text(n.label.trim()),
                prob: hu_text(n.prob.trim()),
                result: n.result.trim(),
                parent,
                depth,
                kids: Vec::new(),
                path,
            });
            out[parent].kids.push(idx);
            walk(&n.children, idx, depth + 1, out);
        }
    }
    let mut out = vec![Flat {
        label: hu_text(spec.root.trim()),
        prob: String::new(),
        result: "",
        parent: 0,
        depth: 0,
        kids: Vec::new(),
        path: Vec::new(),
    }];
    walk(&spec.branches, 0, 1, &mut out);
    out
}

/// A decimal point between two digits becomes the Hungarian comma.
fn hu_text(s: &str) -> String {
    let ch: Vec<char> = s.chars().collect();
    ch.iter()
        .enumerate()
        .map(|(i, &x)| {
            if x == '.'
                && i > 0
                && ch.get(i + 1).is_some_and(char::is_ascii_digit)
                && ch[i - 1].is_ascii_digit()
            {
                ','
            } else {
                x
            }
        })
        .collect()
}

// ---------------------------------------------------------------- exact products

/// A non-negative rational parsed from `0,3`, `0.25`, `7`, `1/6`; `decimal` when typed with a decimal sign.
#[derive(Clone, Copy)]
struct Q {
    n: i128,
    d: i128,
    decimal: bool,
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn digits(t: &str) -> Option<i128> {
    if t.is_empty() || t.len() > 9 || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

fn parse_q(s: &str) -> Option<Q> {
    let s = s.trim();
    if s.is_empty() || s.len() > MAX_PROB {
        return None;
    }
    if let Some((a, b)) = s.split_once('/') {
        let (n, d) = (digits(a.trim())?, digits(b.trim())?);
        return (d != 0).then_some(Q { n, d, decimal: false });
    }
    match s.split_once([',', '.']) {
        Some((i, f)) => {
            let n = digits(&format!("{i}{f}"))?;
            Some(Q {
                n,
                d: 10i128.checked_pow(u32::try_from(f.len()).ok()?)?,
                decimal: true,
            })
        }
        None => Some(Q {
            n: digits(s)?,
            d: 1,
            decimal: false,
        }),
    }
}

fn mul(a: Q, b: Q) -> Option<Q> {
    let n = a.n.checked_mul(b.n)?;
    let d = a.d.checked_mul(b.d)?;
    let g = gcd(n, d).max(1);
    let (n, d) = (n / g, d / g);
    (n < 1_000_000_000_000_000 && d < 1_000_000_000_000_000).then_some(Q {
        n,
        d,
        decimal: a.decimal || b.decimal,
    })
}

/// Decimal with a comma when the typed numbers were decimals and the result is exact (≤ 8 places); else a fraction.
fn show_q(q: Q) -> String {
    if q.d == 1 {
        return q.n.to_string();
    }
    if q.decimal {
        let (mut rest, mut twos, mut fives) = (q.d, 0u32, 0u32);
        while rest % 2 == 0 {
            rest /= 2;
            twos += 1;
        }
        while rest % 5 == 0 {
            rest /= 5;
            fives += 1;
        }
        let k = twos.max(fives);
        if rest == 1 && k <= 8 {
            let scaled = q.n * 10i128.pow(k) / q.d;
            let mut t = format!("{scaled:0>width$}", width = k as usize + 1);
            t.insert(t.len() - k as usize, ',');
            return t;
        }
    }
    format!("{}/{}", q.n, q.d)
}

/// The path's edge labels multiplied: a number when all of them are, else joined with `·`.
fn product(labels: &[&str]) -> Option<String> {
    if labels.is_empty() {
        return None;
    }
    let mut acc = Some(Q {
        n: 1,
        d: 1,
        decimal: false,
    });
    for l in labels {
        acc = match (acc, parse_q(l)) {
            (Some(a), Some(b)) => mul(a, b),
            _ => None,
        };
    }
    Some(acc.map_or_else(|| labels.join(" · "), show_q))
}

/// Outcome name of a leaf: the labels on its path (`FF`, or `piros, kék` for words).
fn outcome(f: &[Flat], leaf: usize) -> String {
    let mut names: Vec<&str> = Vec::new();
    let mut i = leaf;
    while i != 0 {
        if !f[i].label.is_empty() {
            names.push(&f[i].label);
        }
        i = f[i].parent;
    }
    names.reverse();
    // Single letters run together (FF); anything longer, or digits ("10", "5"), is separated.
    let short = names
        .iter()
        .all(|n| n.chars().count() == 1 && n.chars().all(char::is_alphabetic));
    names.join(if short { "" } else { ", " })
}

/// Longest text printed beside a leaf. Real ones (`P(piros, kék) = 0,12`) are far shorter; four 40-character names
/// with their probabilities would make the figure wider than any page.
const MAX_LEAF_TEXT: usize = 48;

fn leaf_text(spec: &TreeSpec, f: &[Flat], leaf: usize) -> Option<String> {
    leaf_text_full(spec, f, leaf).map(|t| {
        if t.chars().count() > MAX_LEAF_TEXT {
            let mut cut: String = t.chars().take(MAX_LEAF_TEXT - 1).collect();
            cut.push('…');
            cut
        } else {
            t
        }
    })
}

fn leaf_text_full(spec: &TreeSpec, f: &[Flat], leaf: usize) -> Option<String> {
    if !spec.show_product && !spec.show_outcomes {
        return None;
    }
    let name = outcome(f, leaf);
    if !spec.show_product {
        return (!name.is_empty()).then_some(name);
    }
    let value = if f[leaf].result.is_empty() {
        let mut labels: Vec<&str> = Vec::new();
        let mut i = leaf;
        let mut missing = false;
        while i != 0 {
            if f[i].prob.is_empty() {
                // An edge without a probability: no product (a partial one would print a wrong number).
                missing = true;
            } else {
                labels.push(&f[i].prob);
            }
            i = f[i].parent;
        }
        labels.reverse();
        if missing { None } else { product(&labels) }
    } else {
        Some(hu_text(f[leaf].result))
    };
    match (name.is_empty(), value) {
        (false, Some(v)) => Some(format!("P({name}) = {v}")),
        (false, None) => Some(format!("P({name})")),
        (true, v) => v,
    }
}

// ---------------------------------------------------------------- drawing

struct Drawn {
    svg: Svg,
    regions: Vec<HitRegion>,
    alt: String,
}

/// Distance from the centre of a box with half sizes `(hw, hh)` to its border along the unit direction `d`.
fn reach(hw: f64, hh: f64, d: P) -> f64 {
    let tx = if d.x.abs() > 1e-9 {
        hw / d.x.abs()
    } else {
        f64::INFINITY
    };
    let ty = if d.y.abs() > 1e-9 {
        hh / d.y.abs()
    } else {
        f64::INFINITY
    };
    tx.min(ty)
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

fn draw(spec: &TreeSpec, opts: &RenderOpts) -> Result<Drawn, DiagramError> {
    validate(spec)?;
    let width_mm = opts
        .print_width_mm
        .filter(|w| w.is_finite())
        .unwrap_or(DEFAULT_WIDTH_MM)
        .clamp(50.0, 170.0);
    let target = width_mm * PX_MM - 12.0;
    let td = spec.orientation == TreeOrientation::TopDown;
    let f = flatten(spec);
    let n = f.len();
    let levels = f.iter().map(|x| x.depth).max().unwrap_or(1);

    // Half sizes of every node box.
    let half: Vec<(f64, f64)> = f
        .iter()
        .map(|x| {
            if x.label.is_empty() {
                (DOT, DOT)
            } else {
                let (w, a, d) = text_metrics(&x.label, LABEL);
                ((w / 2.0).max(DOT), ((a + d) / 2.0).max(DOT))
            }
        })
        .collect();
    let leaves: Vec<usize> = (0..n).filter(|&i| i != 0 && f[i].kids.is_empty()).collect();
    let extras: Vec<Option<String>> = leaves.iter().map(|&l| leaf_text(spec, &f, l)).collect();
    let extra_w = extras
        .iter()
        .flatten()
        .map(|t| text_metrics(t, LABEL).0)
        .fold(0.0, f64::max);

    // Cross-axis position: leaves evenly spaced, parents centred over their first and last child.
    let pitch = if td {
        let widest = leaves.iter().map(|&l| half[l].0 * 2.0).fold(extra_w, f64::max);
        (widest + 18.0).max(36.0).min(1700.0 / leaves.len() as f64)
    } else {
        ROW.min(1700.0 / leaves.len() as f64)
    };
    let mut cross = vec![0.0; n];
    for (k, &l) in leaves.iter().enumerate() {
        cross[l] = k as f64 * pitch;
    }
    for i in (0..n).rev() {
        if let (Some(&a), Some(&b)) = (f[i].kids.first(), f[i].kids.last()) {
            cross[i] = (cross[a] + cross[b]) / 2.0;
        }
    }

    // Level-axis position: columns as wide as their widest label, with equal gaps between them.
    let along = |i: usize| if td { half[i].1 } else { half[i].0 };
    let col: Vec<f64> = (0..=levels)
        .map(|d| (0..n).filter(|&i| f[i].depth == d).map(along).fold(DOT, f64::max))
        .collect();
    let gap = if td {
        LEVEL
    } else {
        let used: f64 =
            col.iter().map(|h| 2.0 * h).sum::<f64>() + if extra_w > 0.0 { extra_w + 16.0 } else { 0.0 };
        ((target - used) / levels as f64).clamp(44.0, 120.0)
    };
    let mut axis = vec![0.0; levels + 1];
    for d in 1..=levels {
        axis[d] = axis[d - 1] + col[d - 1] + gap + col[d];
    }
    let centre = |i: usize| {
        let a = axis[f[i].depth];
        if td { p(cross[i], a) } else { p(a, cross[i]) }
    };

    let mut svg = Svg::new();
    let mut placer = LabelPlacer::new(None);
    let line = Stroke::solid(0.4 * PX_MM);

    // Edges.
    for i in 1..n {
        let (pa, pb) = (centre(f[i].parent), centre(i));
        let dir = (pb - pa).norm();
        let hp = half[f[i].parent];
        let start = pa + dir * (reach(hp.0, hp.1, dir) + 2.5);
        let end = pb - dir * (reach(half[i].0, half[i].1, dir) + 2.5);
        svg.line(start, end, &line);
        let steps = (start.dist(end) / 8.0).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let q = start.lerp(end, k as f64 / steps as f64);
            placer.block(Rect {
                x0: q.x - 2.0,
                y0: q.y - 2.0,
                x1: q.x + 2.0,
                y1: q.y + 2.0,
            });
        }
    }
    // Node labels on top; they also keep the edge labels away.
    let mut regions = Vec::new();
    for i in 0..n {
        let q = centre(i);
        if f[i].label.is_empty() {
            svg.dot(q, DOT);
        } else {
            svg.text_centered(q, &f[i].label, LABEL);
        }
        placer.block(Rect {
            x0: q.x - half[i].0 - 1.0,
            y0: q.y - half[i].1 - 1.0,
            x1: q.x + half[i].0 + 1.0,
            y1: q.y + half[i].1 + 1.0,
        });
        if i != 0 {
            let id: Vec<String> = f[i].path.iter().map(ToString::to_string).collect();
            regions.push(HitRegion {
                id: format!("node:{}", id.join(".")),
                kind: HitKind::Point,
                path: circle_path(q, half[i].0.max(half[i].1).max(9.0)),
            });
        }
    }
    // Edge probabilities beside their edge, on the outer side (above when going up, below when going down).
    for (i, node) in f.iter().enumerate().take(n).skip(1) {
        if node.prob.is_empty() {
            continue;
        }
        let (pa, pb) = (centre(node.parent), centre(i));
        let dir = (pb - pa).norm();
        let perp = dir.perp();
        let side = if td {
            if dir.x < -1e-6 { perp } else { -perp }
        } else if dir.y > 1e-6 {
            perp
        } else {
            -perp
        };
        let at = placer.place(pa.lerp(pb, 0.58), side, 3.2, &node.prob, SMALL);
        svg.text_centered(at, &node.prob, SMALL);
    }
    // Leaf column (left-to-right) or row (top-down), aligned.
    let end = axis[levels] + col[levels] + 14.0;
    for (k, &l) in leaves.iter().enumerate() {
        let Some(text) = &extras[k] else { continue };
        if td {
            let y = end + LABEL * 0.45;
            svg.text(
                baseline_for_center(p(cross[l], y), LABEL),
                text,
                LABEL,
                Anchor::Middle,
            );
        } else {
            svg.text(
                baseline_for_center(p(end, cross[l]), LABEL),
                text,
                LABEL,
                Anchor::Start,
            );
        }
    }

    Ok(Drawn {
        svg,
        regions,
        alt: alt(spec, &f, &leaves, levels),
    })
}

fn alt(spec: &TreeSpec, f: &[Flat], leaves: &[usize], levels: usize) -> String {
    let first: Vec<String> = f[0]
        .kids
        .iter()
        .map(|&i| {
            let name = if f[i].label.is_empty() { "ág" } else { &f[i].label };
            if f[i].prob.is_empty() {
                name.to_owned()
            } else {
                format!("{name} ({})", f[i].prob)
            }
        })
        .collect();
    let mut s = format!(
        "Valószínűségi fa: {levels} szint, {} kimenet. Az első szint ágai: {}.",
        leaves.len(),
        plain(&first.join(", "))
    );
    if spec.show_product || spec.show_outcomes {
        let list: Vec<String> = leaves
            .iter()
            .filter_map(|&l| leaf_text(spec, f, l))
            .map(|t| plain(&t))
            .collect();
        if !list.is_empty() {
            s.push_str(&format!(" Kimenetek: {}.", list.join("; ")));
        }
    }
    s
}

pub fn render(spec: &TreeSpec, opts: &RenderOpts) -> Result<RenderedDiagram, DiagramError> {
    let d = draw(spec, opts)?;
    let (svg, width, height) = d.svg.finish(6.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu: d.alt,
    })
}

pub fn hit_regions(spec: &TreeSpec, opts: &RenderOpts) -> Vec<HitRegion> {
    draw(spec, opts).map(|d| d.regions).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products_are_exact() {
        assert_eq!(product(&["0,3", "0,3"]).as_deref(), Some("0,09"));
        assert_eq!(product(&["0,5", "0,2"]).as_deref(), Some("0,1"));
        assert_eq!(product(&["1/6", "5/6"]).as_deref(), Some("5/36"));
        assert_eq!(product(&["1/2", "1/2"]).as_deref(), Some("1/4"));
        assert_eq!(product(&["0,5", "1/3"]).as_deref(), Some("1/6"));
        assert_eq!(product(&["0,25", "4"]).as_deref(), Some("1"));
        assert_eq!(product(&["p", "p"]).as_deref(), Some("p · p"));
        assert_eq!(product(&["0,4", "q"]).as_deref(), Some("0,4 · q"));
        assert_eq!(product(&["0", "0,3"]).as_deref(), Some("0"));
        assert_eq!(product(&[]), None);
    }

    #[test]
    fn decimal_points_become_commas() {
        assert_eq!(hu_text("0.35"), "0,35");
        assert_eq!(hu_text("a.b"), "a.b");
        assert_eq!(hu_text("1. ág"), "1. ág");
    }
}
