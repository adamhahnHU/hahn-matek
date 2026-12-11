//! Student answer spaces (2026-11-30, ADR-008 §4): resolution of the effective [`AnswerSpace`] for a task, clamping
//! of teacher-entered values, and the print-safe SVGs of the squared grid and the empty coordinate system (shared by
//! the Typst PDF — as vector — and the `.docx`, as a 300 DPI raster plus the original SVG).

use std::fmt::Write as _;

use hm_store::model::{AnswerSpace, PrintPrefs, SheetItem, Worksheet};

use crate::fonts::TEXT_FAMILY;

/// Squared-grid cell (mm), like a Hungarian math notebook.
pub(crate) const GRID_CELL_MM: f64 = 5.0;
/// Light grey of grid lines (also used by the diagrams crate's grid).
const GRID_GREY: &str = "#a6a6a6";
/// SVG px per mm (96 dpi user units).
const PX_PER_MM: f64 = 96.0 / 25.4;

const MAX_LINES: u8 = 30;
const MIN_HEIGHT_MM: u16 = 5;
const MAX_HEIGHT_MM: u16 = 240;
const MAX_AXIS: i8 = 20;
const MAX_TABLE_VALUES: usize = 12;
/// Fill-in tables and I/H grids: at most 12 rows / columns / statements (ADR-027).
const MAX_CELLS: usize = 12;

/// The answer spaces of one task, already clamped (ADR-019).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TaskAnswers {
    /// Under sub-part `i` (index = part; `a)` = 0). Only as long as the task has sub-parts.
    pub parts: Vec<Option<AnswerSpace>>,
    /// After the whole task, in print order: blocks of parts that no longer exist (in part order), then the end slot.
    pub end: Vec<AnswerSpace>,
}

impl TaskAnswers {
    /// The space printed under sub-part `i`, if any.
    pub fn part(&self, i: usize) -> Option<&AnswerSpace> {
        self.parts.get(i).and_then(Option::as_ref)
    }

    /// Whether any space carries a filled key (it then prints on the solution sheet, ADR-027 §2).
    pub fn has_keys(&self) -> bool {
        self.parts
            .iter()
            .flatten()
            .chain(&self.end)
            .any(AnswerSpace::has_key)
    }
}

/// Answer spaces of `item` with `part_count` detected sub-parts: its own blocks → the sheet default → the doc type's
/// default from the print preferences (the defaults always go after the whole task). At most one block per slot
/// (the first wins); blocks of missing parts fall back to the end of the task.
pub(crate) fn resolve(
    item: &SheetItem,
    ws: &Worksheet,
    prefs: &PrintPrefs,
    part_count: usize,
) -> TaskAnswers {
    let doc_default = &prefs.doc_type(&ws.doc_type).default_answer;
    let mut out = TaskAnswers {
        parts: vec![None; part_count],
        end: Vec::new(),
    };
    let Some(blocks) = item.answer_blocks() else {
        let space = ws.doc.default_answer.as_ref().unwrap_or(doc_default);
        out.end.extend(sanitize(space));
        return out;
    };
    let mut seen_parts: Vec<u8> = Vec::new();
    let mut orphans: Vec<(u8, AnswerSpace)> = Vec::new();
    let mut end: Option<Option<AnswerSpace>> = None;
    for b in blocks {
        match b.part {
            None => {
                if end.is_none() {
                    end = Some(sanitize(&b.space));
                }
            }
            Some(p) => {
                if seen_parts.contains(&p) {
                    continue;
                }
                seen_parts.push(p);
                let space = sanitize(&b.space);
                match out.parts.get_mut(usize::from(p)) {
                    Some(slot) => *slot = space,
                    None => orphans.extend(space.map(|s| (p, s))),
                }
            }
        }
    }
    orphans.sort_by_key(|(p, _)| *p);
    out.end.extend(orphans.into_iter().map(|(_, s)| s));
    out.end.extend(end.flatten());
    out
}

/// Clamps an answer space to sane, printable values (`None` = print nothing).
pub(crate) fn sanitize(space: &AnswerSpace) -> Option<AnswerSpace> {
    let h = |v: u16| v.clamp(MIN_HEIGHT_MM, MAX_HEIGHT_MM);
    Some(match space {
        AnswerSpace::None => return None,
        AnswerSpace::Lines { count } => {
            if *count == 0 {
                return None;
            }
            AnswerSpace::Lines {
                count: (*count).min(MAX_LINES),
            }
        }
        AnswerSpace::Grid { height_mm } => AnswerSpace::Grid {
            height_mm: h(*height_mm),
        },
        AnswerSpace::Blank { height_mm } => AnswerSpace::Blank {
            height_mm: h(*height_mm),
        },
        AnswerSpace::Coordinate {
            x_min,
            x_max,
            y_min,
            y_max,
        } => {
            let (x_min, x_max) = axis_range(*x_min, *x_max);
            let (y_min, y_max) = axis_range(*y_min, *y_max);
            AnswerSpace::Coordinate {
                x_min,
                x_max,
                y_min,
                y_max,
            }
        }
        AnswerSpace::ValueTable {
            header,
            values,
            row_label,
        } => {
            let values: Vec<String> = values.iter().take(MAX_TABLE_VALUES).cloned().collect();
            if values.is_empty() {
                return None;
            }
            AnswerSpace::ValueTable {
                header: header.clone(),
                values,
                row_label: row_label.clone(),
            }
        }
        AnswerSpace::Choice { label, key } => AnswerSpace::Choice {
            label: label
                .as_deref()
                .map(crate::content::clean_text)
                .filter(|l| !l.is_empty()),
            // One letter (or a short code such as `B` / `AC`), upper case.
            key: key
                .as_deref()
                .map(|k| crate::content::clean_text(k).to_uppercase())
                .filter(|k| !k.is_empty())
                .map(|k| k.chars().take(4).collect()),
        },
        AnswerSpace::TrueFalse { count, key } => {
            let count = (*count).min(MAX_CELLS as u8);
            if count == 0 {
                return None;
            }
            AnswerSpace::TrueFalse {
                count,
                key: key
                    .as_ref()
                    .map(|k| k.iter().copied().take(usize::from(count)).collect()),
            }
        }
        AnswerSpace::Table {
            header_row,
            header_col,
            cells,
        } => {
            let cols = cells.iter().map(Vec::len).max().unwrap_or(0).min(MAX_CELLS);
            let cells: Vec<Vec<hm_store::model::AnswerCell>> = cells
                .iter()
                .take(MAX_CELLS)
                .map(|r| {
                    let mut r: Vec<_> = r.iter().take(cols).cloned().collect();
                    r.resize(cols, hm_store::model::AnswerCell::default());
                    r
                })
                .collect();
            if cols == 0 || cells.is_empty() {
                return None;
            }
            AnswerSpace::Table {
                header_row: *header_row,
                header_col: *header_col,
                cells,
            }
        }
        AnswerSpace::BoxPlotTemplate { min, max, step, key } => {
            let (lo, hi) = if min <= max { (*min, *max) } else { (*max, *min) };
            // Bounded magnitudes keep `hi - lo` finite and the tick loop short.
            let sane = |v: f64| v.is_finite() && v.abs() <= MAX_BOX_PLOT_VALUE;
            if !sane(lo) || !sane(hi) || hi - lo < 1e-9 {
                return None;
            }
            let key = key
                .as_ref()
                .filter(|k| k.len() == 5 && k.iter().all(|v| sane(*v)))
                .map(|k| {
                    let mut k = k.clone();
                    k.sort_by(f64::total_cmp);
                    k
                });
            // A key outside the axis widens it, so the drawn box stays on the paper.
            let (lo, hi) = match &key {
                Some(k) => (lo.min(k[0]), hi.max(k[4])),
                None => (lo, hi),
            };
            // At most 40 ticks; a missing or absurd step becomes a sensible one.
            let step = if step.is_finite() && *step > 0.0 && (hi - lo) / step <= 40.0 {
                *step
            } else {
                nice_step((hi - lo) / 10.0)
            };
            AnswerSpace::BoxPlotTemplate {
                min: lo,
                max: hi,
                step,
                key,
            }
        }
        AnswerSpace::Figure {
            spec,
            solution_spec,
            width_mm,
        } => AnswerSpace::Figure {
            spec: spec.clone(),
            solution_spec: solution_spec.clone(),
            width_mm: width_mm.map(|w| w.clamp(20, 170)),
        },
        AnswerSpace::ShortAnswer { unit, label, boxed } => {
            let clean = |s: &Option<String>| {
                s.as_deref()
                    .map(crate::content::clean_text)
                    .filter(|u| !u.is_empty())
            };
            AnswerSpace::ShortAnswer {
                unit: clean(unit),
                label: clean(label),
                boxed: *boxed,
            }
        }
    })
}

/// Largest absolute box-plot value accepted (axis ends and key).
const MAX_BOX_PLOT_VALUE: f64 = 1e9;

/// 1, 2 or 5 × a power of ten, at least `raw`.
fn nice_step(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let p = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * p)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * p)
}

/// An axis range that contains 0 (the axes always cross at the origin), has at least one unit on each side and
/// stays within ±20.
fn axis_range(a: i8, b: i8) -> (i8, i8) {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let lo = lo.clamp(-MAX_AXIS, -1);
    let hi = hi.clamp(1, MAX_AXIS);
    (lo, hi)
}

/// Width (mm) of the squared grid in a column of `column_mm`: a whole number of cells.
pub(crate) fn grid_width_mm(column_mm: f64) -> f64 {
    ((column_mm / GRID_CELL_MM).floor() * GRID_CELL_MM).max(GRID_CELL_MM)
}

fn n(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn svg_open(w_mm: f64, h_mm: f64) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}px\" height=\"{}px\" viewBox=\"0 0 {} {}\">\n\
         <rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"#fff\" stroke=\"none\" stroke-width=\"0\"/>\n",
        n(w_mm * PX_PER_MM),
        n(h_mm * PX_PER_MM),
        n(w_mm),
        n(h_mm),
        n(w_mm),
        n(h_mm)
    )
}

fn line(out: &mut String, x1: f64, y1: f64, x2: f64, y2: f64, color: &str, width: f64) {
    let _ = writeln!(
        out,
        "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{color}\" stroke-width=\"{}\"/>",
        n(x1),
        n(y1),
        n(x2),
        n(y2),
        n(width)
    );
}

fn text(out: &mut String, x: f64, y: f64, size: f64, anchor: &str, italic: bool, s: &str) {
    let _ = writeln!(
        out,
        "<text x=\"{}\" y=\"{}\" font-family=\"{TEXT_FAMILY}\" font-size=\"{}\" text-anchor=\"{anchor}\"{} fill=\"#000\">{s}</text>",
        n(x),
        n(y),
        n(size),
        if italic { " font-style=\"italic\"" } else { "" }
    );
}

/// 5 mm squared grid of `width_mm × height_mm` (both rounded to whole cells). Returns `(svg, width_mm, height_mm)`.
pub(crate) fn grid_svg(width_mm: f64, height_mm: f64) -> (String, f64, f64) {
    let cols = (width_mm / GRID_CELL_MM).floor().max(1.0);
    let rows = (height_mm / GRID_CELL_MM).round().max(1.0);
    let (w, h) = (cols * GRID_CELL_MM, rows * GRID_CELL_MM);
    let mut s = svg_open(w, h);
    // Lines sit inside the box (half a stroke from the edges), so nothing is clipped.
    let sw = 0.2;
    let edge = |v: f64, max: f64| v.clamp(sw / 2.0, max - sw / 2.0);
    let mut x = 0.0;
    while x <= w + 1e-6 {
        let xx = edge(x, w);
        line(&mut s, xx, 0.0, xx, h, GRID_GREY, sw);
        x += GRID_CELL_MM;
    }
    let mut y = 0.0;
    while y <= h + 1e-6 {
        let yy = edge(y, h);
        line(&mut s, 0.0, yy, w, yy, GRID_GREY, sw);
        y += GRID_CELL_MM;
    }
    s.push_str("</svg>\n");
    (s, w, h)
}

/// Unit length (mm) of an empty coordinate system spanning `span_x` units in a column of `column_mm`: 1 cm, smaller
/// only when the system would not fit.
pub(crate) fn coordinate_unit_mm(span_x: f64, column_mm: f64) -> f64 {
    (column_mm / (span_x + 1.6)).clamp(3.0, 10.0)
}

/// Empty coordinate system to draw into: light 1-unit grid, axes with arrows, `x`, `y`, `O`, unit ticks `1`.
/// Returns `(svg, width_mm, height_mm)`.
pub(crate) fn coordinate_svg(
    x_min: i8,
    x_max: i8,
    y_min: i8,
    y_max: i8,
    column_mm: f64,
) -> (String, f64, f64) {
    let (x0, x1, y0, y1) = (
        f64::from(x_min),
        f64::from(x_max),
        f64::from(y_min),
        f64::from(y_max),
    );
    let u = coordinate_unit_mm(x1 - x0, column_mm);
    let over = 0.6 * u; // axis overshoot beyond the grid (arrow)
    let pad = 2.0;
    let left = pad;
    let top = pad + over + 1.5;
    let w = left + (x1 - x0) * u + over + 4.0;
    let h = top + (y1 - y0) * u + pad + 3.0;
    let sx = |x: f64| left + (x - x0) * u;
    let sy = |y: f64| top + (y1 - y) * u;
    let mut s = svg_open(w, h);
    // Grid.
    let gw = 0.18;
    for k in 0..=i32::from(x_max - x_min) {
        let x = sx(x0 + f64::from(k));
        line(&mut s, x, sy(y1), x, sy(y0), GRID_GREY, gw);
    }
    for k in 0..=i32::from(y_max - y_min) {
        let y = sy(y0 + f64::from(k));
        line(&mut s, sx(x0), y, sx(x1), y, GRID_GREY, gw);
    }
    // Axes with arrow heads.
    let aw = 0.35;
    let (ox, oy) = (sx(0.0), sy(0.0));
    let x_tip = sx(x1) + over;
    let y_tip = sy(y1) - over;
    line(&mut s, sx(x0), oy, x_tip - 1.2, oy, "#000", aw);
    line(&mut s, ox, sy(y0), ox, y_tip + 1.2, "#000", aw);
    let ah = 2.2; // arrow length
    let hw = 0.9; // arrow half width
    let _ = writeln!(
        s,
        "<polygon points=\"{},{} {},{} {},{}\" fill=\"#000\" stroke=\"#000\" stroke-width=\"0.1\"/>",
        n(x_tip),
        n(oy),
        n(x_tip - ah),
        n(oy - hw),
        n(x_tip - ah),
        n(oy + hw)
    );
    let _ = writeln!(
        s,
        "<polygon points=\"{},{} {},{} {},{}\" fill=\"#000\" stroke=\"#000\" stroke-width=\"0.1\"/>",
        n(ox),
        n(y_tip),
        n(ox - hw),
        n(y_tip + ah),
        n(ox + hw),
        n(y_tip + ah)
    );
    // Labels (sizes in mm: 4.2 mm ≈ 12 pt).
    let fs = 4.0;
    let small = 3.4;
    text(&mut s, x_tip - 0.5, oy + 4.6, fs, "end", true, "x");
    text(&mut s, ox + 1.6, y_tip + 3.2, fs, "start", true, "y");
    text(&mut s, ox - 1.0, oy + 4.0, fs, "end", false, "O");
    // Unit ticks.
    let tick = 0.9;
    line(&mut s, sx(1.0), oy - tick, sx(1.0), oy + tick, "#000", aw);
    text(&mut s, sx(1.0), oy + 4.0, small, "middle", false, "1");
    line(&mut s, ox - tick, sy(1.0), ox + tick, sy(1.0), "#000", aw);
    text(&mut s, ox - 1.4, sy(1.0) + 1.2, small, "end", false, "1");
    s.push_str("</svg>\n");
    (s, w, h)
}

/// A number in Hungarian notation for print: decimal comma, real minus sign, no trailing zeros (`2,5`, `−3`).
pub(crate) fn hu_number(v: f64) -> String {
    let s = n(v).replace('.', ",");
    match s.strip_prefix('-') {
        Some(rest) => format!("\u{2212}{rest}"),
        None => s,
    }
}

/// Height (mm) of the box plot axis area.
const BOX_PLOT_H_MM: f64 = 24.0;

/// The scaled axis of a box plot template (ticks every `step`, labelled), and with `key` the drawn box: whiskers to
/// the minimum and maximum, the box from the lower to the upper quartile, the median line. Width = `width_mm`.
/// Returns `(svg, width_mm, height_mm)`.
pub(crate) fn box_plot_svg(
    min: f64,
    max: f64,
    step: f64,
    key: Option<&[f64]>,
    width_mm: f64,
) -> (String, f64, f64) {
    let (w, h) = (width_mm.clamp(60.0, 160.0), BOX_PLOT_H_MM);
    let pad = 6.0;
    let sx = |v: f64| pad + (v - min) / (max - min) * (w - 2.0 * pad);
    let axis_y = h - 8.0;
    let mut s = svg_open(w, h);
    let aw = 0.35;
    line(&mut s, sx(min) - 2.0, axis_y, sx(max) + 3.0, axis_y, "#000", aw);
    let _ = writeln!(
        s,
        "<polygon points=\"{},{} {},{} {},{}\" fill=\"#000\" stroke=\"#000\" stroke-width=\"0.1\"/>",
        n(sx(max) + 4.5),
        n(axis_y),
        n(sx(max) + 2.3),
        n(axis_y - 0.9),
        n(sx(max) + 2.3),
        n(axis_y + 0.9)
    );
    // Ticks; labels only as often as they fit (at least 7 mm apart).
    let ticks = ((max - min) / step).round().clamp(1.0, 200.0) as usize;
    let every = ((7.0 / ((w - 2.0 * pad) / ticks as f64)).ceil() as usize).max(1);
    for k in 0..=ticks {
        let v = min + step * k as f64;
        if v > max + step * 1e-6 {
            break;
        }
        let x = sx(v);
        line(&mut s, x, axis_y - 1.0, x, axis_y + 1.0, "#000", aw);
        if k % every == 0 {
            text(&mut s, x, axis_y + 4.6, 3.2, "middle", false, &hu_number(v));
        }
    }
    if let Some(k) = key.filter(|k| k.len() == 5) {
        let (y0, y1) = (3.0, axis_y - 5.0);
        let mid = (y0 + y1) / 2.0;
        let sw = 0.45;
        line(&mut s, sx(k[0]), mid, sx(k[1]), mid, "#000", sw);
        line(&mut s, sx(k[3]), mid, sx(k[4]), mid, "#000", sw);
        for v in [k[0], k[4]] {
            line(&mut s, sx(v), mid - 2.5, sx(v), mid + 2.5, "#000", sw);
        }
        let _ = writeln!(
            s,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#000\" stroke-width=\"{}\"/>",
            n(sx(k[1])),
            n(y0),
            n((sx(k[3]) - sx(k[1])).max(0.1)),
            n(y1 - y0),
            n(sw)
        );
        line(&mut s, sx(k[2]), y0, sx(k[2]), y1, "#000", sw);
    }
    s.push_str("</svg>\n");
    (s, w, h)
}

/// A diagram used as an answer area (ADR-027): its SVG and print width in mm (`width_mm`, else its natural size),
/// at most `column_mm`, and the matching height. `None` when it does not render.
pub(crate) fn figure_svg(
    render: fn(&hm_diagrams::DiagramSpec) -> Result<hm_diagrams::RenderedDiagram, hm_diagrams::DiagramError>,
    spec: &hm_diagrams::DiagramSpec,
    width_mm: Option<u16>,
    column_mm: f64,
) -> Option<(String, f64, f64)> {
    let r = render(spec).ok().filter(|r| r.width > 0.0 && r.height > 0.0)?;
    let natural = r.width / PX_PER_MM;
    let w = width_mm.map_or(natural, f64::from).min(column_mm).max(10.0);
    let h = w * r.height / r.width;
    Some((r.svg, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_clamps_values() {
        assert_eq!(sanitize(&AnswerSpace::None), None);
        assert_eq!(sanitize(&AnswerSpace::Lines { count: 0 }), None);
        assert_eq!(
            sanitize(&AnswerSpace::Lines { count: 200 }),
            Some(AnswerSpace::Lines { count: MAX_LINES })
        );
        assert_eq!(
            sanitize(&AnswerSpace::Grid { height_mm: 1 }),
            Some(AnswerSpace::Grid { height_mm: 5 })
        );
        assert_eq!(
            sanitize(&AnswerSpace::Coordinate {
                x_min: 3,
                x_max: -4,
                y_min: 2,
                y_max: 100
            }),
            Some(AnswerSpace::Coordinate {
                x_min: -4,
                x_max: 3,
                y_min: -1,
                y_max: 20
            })
        );
        assert_eq!(
            sanitize(&AnswerSpace::ValueTable {
                header: "x".into(),
                values: vec![],
                row_label: "f(x)".into()
            }),
            None
        );
    }

    #[test]
    fn box_plot_and_numbers() {
        assert_eq!(hu_number(2.5), "2,5");
        assert_eq!(hu_number(-3.0), "\u{2212}3");
        let (svg, w, _) = box_plot_svg(0.0, 20.0, 1.0, Some(&[2.0, 5.0, 8.0, 12.0, 19.0]), 140.0);
        roxmltree::Document::parse(&svg).unwrap();
        assert_eq!(w, 140.0);
        // Review: huge ranges are refused (they used to loop for ever); a key outside the axis widens it.
        let bp = |min: f64, max: f64, key: Option<Vec<f64>>| AnswerSpace::BoxPlotTemplate {
            min,
            max,
            step: 1.0,
            key,
        };
        assert_eq!(sanitize(&bp(-1e308, 1e308, None)), None);
        assert!(matches!(
            sanitize(&bp(0.0, 10.0, Some(vec![-2.0, 1.0, 3.0, 5.0, 12.0]))),
            Some(AnswerSpace::BoxPlotTemplate { min, max, .. }) if min == -2.0 && max == 12.0
        ));
        assert!(svg.contains("<rect x=") && svg.contains(">20</text>"));
        let (blank, ..) = box_plot_svg(0.0, 20.0, 1.0, None, 140.0);
        assert_eq!(blank.matches("<rect").count(), 1, "only the white background");
        assert_eq!(nice_step(3.7), 5.0);
        assert_eq!(
            sanitize(&AnswerSpace::BoxPlotTemplate {
                min: 10.0,
                max: 0.0,
                step: 0.0,
                key: Some(vec![9.0, 1.0, 5.0, 3.0, 7.0])
            }),
            Some(AnswerSpace::BoxPlotTemplate {
                min: 0.0,
                max: 10.0,
                step: 1.0,
                key: Some(vec![1.0, 3.0, 5.0, 7.0, 9.0])
            })
        );
    }

    #[test]
    fn svgs_are_well_formed_and_sized() {
        let (g, w, h) = grid_svg(170.0, 42.0);
        assert_eq!((w, h), (170.0, 40.0));
        roxmltree::Document::parse(&g).unwrap();
        let (c, w, _) = coordinate_svg(-5, 5, -4, 4, 170.0);
        roxmltree::Document::parse(&c).unwrap();
        assert!(w > 100.0 && w < 125.0, "{w}");
        assert!(c.contains(">x</text>") && c.contains(">y</text>") && c.contains(">O</text>"));
        // A narrow column shrinks the unit.
        assert!(coordinate_unit_mm(10.0, 81.0) < 10.0);
    }
}
