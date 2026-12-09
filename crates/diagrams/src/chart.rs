//! F. Statisztikai diagramok (ADR-022): bar, grouped bar, histogram, pie, line, scatter and box plot.
//!
//! Physical sizing from day one (ADR-021 §5): the drawing is laid out in px at 96 dpi for its print width
//! (`RenderOpts::print_width_mm`, default 110 mm), so labels print at ≈ 10 pt and strokes at ≈ 0,45 mm whatever
//! the width. Statistics (box-plot quartiles, pie angles) come from `hm_math_core::stats`.

use std::fmt::Write as _;

use hm_math_core::stats;

use crate::draw::{Fill, LabelPlacer, fill_region, vector_arrow};
use crate::geom::{P, Rect, p};
use crate::num::{c, fnv, hu, hu_dec};
use crate::svg::{Anchor, GRID, Stroke, Svg, plain, text_metrics};
use crate::{
    ChartBlank, ChartSpec, ChartType, DiagramError, HitKind, HitRegion, PieLabel, RenderOpts, RenderedDiagram,
};

/// px per mm at 96 dpi.
const PX_MM: f64 = 96.0 / 25.4;
const DEFAULT_WIDTH_MM: f64 = 110.0;
const MAX_CATEGORIES: usize = 30;
const MAX_SERIES: usize = 3;
const MAX_RAW: usize = 500;
const MAX_PIE: usize = 12;
const MAX_POINTS: usize = 60;
const MAX_TICKS: f64 = 50.0;

struct Style {
    label: f64,
    small: f64,
    main: Stroke,
    thin: Stroke,
    grid: Stroke,
}

/// The fill of series (or pie sector) `i`: the chosen one, else the palette's.
fn fill_of(spec: &ChartSpec, i: usize) -> Fill {
    spec.fills.get(i).copied().unwrap_or(Fill::PALETTE[i % 6])
}

/// A value label above `baseline` (its text baseline when shown); with [`ChartBlank::ValuesHidden`] an empty box
/// whose bottom sits on the same line instead.
fn value_label(svg: &mut Svg, hidden: bool, baseline: P, text: &str, size: f64) {
    if hidden {
        let (_, h) = crate::svg::blank_size("", size);
        svg.blank_at(p(baseline.x, baseline.y + 1.0 - h / 2.0), "", size);
    } else {
        svg.text(baseline, text, size, Anchor::Middle);
    }
}

fn style() -> Style {
    Style {
        label: 13.3,
        small: 12.0,
        main: Stroke::solid(0.45 * PX_MM),
        thin: Stroke::solid(0.25 * PX_MM),
        grid: Stroke {
            color: GRID,
            width: 0.2 * PX_MM,
            dash: None,
        },
    }
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn check_axis(min: Option<f64>, max: Option<f64>, step: Option<f64>) -> Result<(), DiagramError> {
    let vals = [min, max, step];
    if vals.iter().flatten().any(|v| !v.is_finite()) {
        return Err(DiagramError::InvalidRange);
    }
    if let (Some(a), Some(b)) = (min, max)
        && b <= a
    {
        return Err(DiagramError::InvalidRange);
    }
    if let Some(s) = step
        && s <= 0.0
    {
        return Err(DiagramError::InvalidRange);
    }
    if let (Some(a), Some(b), Some(s)) = (min, max, step)
        && (b - a) / s > MAX_TICKS
    {
        return Err(DiagramError::InvalidRange);
    }
    Ok(())
}

/// Limits and data consistency (ADR-022 §4).
pub fn validate(spec: &ChartSpec) -> Result<(), DiagramError> {
    check_axis(spec.y_min, spec.y_max, spec.y_step)?;
    check_axis(spec.x_min, spec.x_max, spec.x_step)?;
    // Bars always start at 0 (ADR-022 §3): the value axis must contain 0.
    let bars = matches!(
        spec.chart,
        ChartType::Bar | ChartType::GroupedBar | ChartType::Histogram
    );
    if bars && (spec.y_min.is_some_and(|v| v > 0.0) || spec.y_max.is_some_and(|v| v < 0.0)) {
        return Err(DiagramError::InvalidRange);
    }
    if spec.fills.len() > MAX_PIE {
        return Err(DiagramError::InvalidCount);
    }
    let n = spec.categories.len();
    match spec.chart {
        ChartType::Bar | ChartType::GroupedBar | ChartType::Histogram | ChartType::Line | ChartType::Pie => {
            let max_cat = if spec.chart == ChartType::Pie {
                MAX_PIE
            } else {
                MAX_CATEGORIES
            };
            if n == 0 || n > max_cat || spec.series.is_empty() || spec.series.len() > MAX_SERIES {
                return Err(DiagramError::InvalidCount);
            }
            for s in &spec.series {
                if s.values.len() != n || !finite(&s.values) {
                    return Err(DiagramError::InvalidData);
                }
            }
            if spec.chart == ChartType::Pie {
                let v = stats::from_f64_slice(&spec.series[0].values).ok_or(DiagramError::InvalidData)?;
                stats::pie_angles(&v).ok_or(DiagramError::InvalidData)?;
            }
        }
        ChartType::Scatter => {
            if spec.points.is_empty() || spec.points.len() > MAX_POINTS {
                return Err(DiagramError::InvalidCount);
            }
            if !spec.points.iter().all(|q| finite(q)) {
                return Err(DiagramError::InvalidData);
            }
        }
        ChartType::BoxPlot => {
            if spec.raw.len() > MAX_RAW {
                return Err(DiagramError::InvalidCount);
            }
            if !finite(&spec.raw) {
                return Err(DiagramError::InvalidData);
            }
            if spec.raw.is_empty() {
                let f = spec.five_number.ok_or(DiagramError::InvalidData)?;
                if !finite(&f) || f.windows(2).any(|w| w[1] < w[0]) {
                    return Err(DiagramError::InvalidData);
                }
            }
        }
    }
    Ok(())
}

/// "Nice" axis `(min, max, step)` covering `[lo, hi]` with about 5–8 steps (1, 2, 2,5, 5 × 10ⁿ).
fn nice_scale(lo: f64, hi: f64) -> (f64, f64, f64) {
    let (lo, hi) = if hi - lo < 1e-9 {
        (lo - 1.0, hi + 1.0)
    } else {
        (lo, hi)
    };
    let raw = (hi - lo) / 6.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| (hi - lo) / s <= 8.0)
        .unwrap_or(10.0 * mag);
    let min = (lo / step + 1e-9).floor() * step;
    let max = (hi / step - 1e-9).ceil() * step;
    (min, max, step)
}

/// The value axis: given bounds win, missing ones come from a nice scale over the data. Always returns a finite,
/// increasing range with at most `MAX_TICKS` steps, even for a lone bound on the wrong side of the data.
fn axis(lo: f64, hi: f64, min: Option<f64>, max: Option<f64>, step: Option<f64>) -> (f64, f64, f64) {
    let (lo, hi) = (min.unwrap_or(lo), max.unwrap_or(hi));
    let (lo, hi) = if hi > lo {
        (lo, hi)
    } else {
        (lo.min(hi), lo.max(hi) + lo.abs().max(1.0))
    };
    let (a, b, s) = nice_scale(lo, hi);
    let (a, b) = (min.unwrap_or(a), max.unwrap_or(b));
    let b = if b > a { b } else { a + s * 5.0 };
    let s = step.unwrap_or(s);
    let s = if (b - a) / s > MAX_TICKS {
        (b - a) / 10.0
    } else {
        s
    };
    (a, b, s)
}

/// `clamp` that never panics (inverted or non-finite bounds give `lo`).
fn clampf(v: f64, lo: f64, hi: f64) -> f64 {
    let v = if v.is_finite() { v } else { lo };
    v.max(lo).min(hi.max(lo))
}

fn ticks(min: f64, max: f64, step: f64) -> Vec<f64> {
    let n = ((max - min) / step + 1e-9).floor() as i64;
    (0..=n.min(MAX_TICKS as i64))
        .map(|k| min + k as f64 * step)
        .collect()
}

fn rect_d(r: &Rect) -> String {
    format!(
        "M{},{} L{},{} L{},{} L{},{} Z",
        c(r.x0),
        c(r.y0),
        c(r.x1),
        c(r.y0),
        c(r.x1),
        c(r.y1),
        c(r.x0),
        c(r.y1)
    )
}

/// One drawing pass: the SVG, the clickable regions and the alt text.
struct Drawn {
    svg: Svg,
    regions: Vec<HitRegion>,
    alt: String,
}

fn type_name(t: ChartType) -> &'static str {
    match t {
        ChartType::Bar => "Oszlopdiagram",
        ChartType::GroupedBar => "Csoportosított oszlopdiagram",
        ChartType::Histogram => "Hisztogram",
        ChartType::Pie => "Kördiagram",
        ChartType::Line => "Vonaldiagram",
        ChartType::Scatter => "Pontdiagram",
        ChartType::BoxPlot => "Doboz-ábra",
    }
}

fn list_alt(items: Vec<String>) -> String {
    let n = items.len();
    let mut s = items.into_iter().take(12).collect::<Vec<_>>().join(", ");
    if n > 12 {
        s.push_str(", …");
    }
    s
}

fn draw(spec: &ChartSpec, opts: &RenderOpts) -> Result<Drawn, DiagramError> {
    validate(spec)?;
    let width_mm = opts
        .print_width_mm
        .filter(|w| w.is_finite())
        .unwrap_or(DEFAULT_WIDTH_MM)
        .clamp(30.0, 170.0);
    let w = width_mm * PX_MM;
    let id = format!("hmc{:08x}", fnv(&serde_json::to_string(spec).unwrap_or_default()));
    let mut d = Drawn {
        svg: Svg::new(),
        regions: Vec::new(),
        alt: String::new(),
    };
    match spec.chart {
        ChartType::Pie => pie(spec, w, &id, &mut d),
        ChartType::BoxPlot => box_plot(spec, w, &mut d),
        ChartType::Scatter => scatter(spec, w, &mut d),
        _ => category_chart(spec, w, &id, &mut d),
    }
    Ok(d)
}

pub fn render(spec: &ChartSpec, opts: &RenderOpts) -> Result<RenderedDiagram, DiagramError> {
    let d = draw(spec, opts)?;
    let (svg, width, height) = d.svg.finish(6.0);
    Ok(RenderedDiagram {
        svg,
        width,
        height,
        alt_hu: d.alt,
    })
}

pub fn hit_regions(spec: &ChartSpec, opts: &RenderOpts) -> Vec<HitRegion> {
    draw(spec, opts).map(|d| d.regions).unwrap_or_default()
}

/// Value axis on the left (ticks, labels, grid) and the title above it. `y(v)` maps values to screen y.
fn value_axis(
    svg: &mut Svg,
    st: &Style,
    spec: &ChartSpec,
    ax: (f64, f64, f64),
    pw: f64,
    y: &dyn Fn(f64) -> f64,
) {
    let (min, max, step) = ax;
    for v in ticks(min, max, step) {
        let yy = y(v);
        if spec.grid && v != min {
            svg.line(p(0.0, yy), p(pw, yy), &st.grid);
        }
        svg.line(p(-4.0, yy), p(0.0, yy), &st.thin);
        svg.text(p(-7.0, yy + 0.34 * st.small), &hu(v), st.small, Anchor::End);
    }
    let top = y(max) - 14.0;
    svg.line(p(0.0, y(min)), p(0.0, top + 6.0), &st.main);
    vector_arrow(svg, p(0.0, top + 8.0), p(0.0, top), &st.main);
    if !spec.y_title.trim().is_empty() {
        svg.text(
            p(8.0, top + 0.6 * st.label),
            &spec.y_title,
            st.label,
            Anchor::Start,
        );
    }
}

fn legend(svg: &mut Svg, st: &Style, spec: &ChartSpec, id: &str, y0: f64, lines: bool) {
    let mut x = 0.0;
    for (i, s) in spec.series.iter().enumerate() {
        if lines {
            svg.line(p(x, y0), p(x + 22.0, y0), &series_stroke(st, i));
            marker(svg, p(x + 11.0, y0), i);
        } else {
            let r = Rect {
                x0: x,
                y0: y0 - 6.0,
                x1: x + 18.0,
                y1: y0 + 6.0,
            };
            fill_region(svg, &format!("{id}-lg{i}"), &rect_d(&r), &r, fill_of(spec, i));
            svg.rect(&r, &st.thin, "none");
        }
        let name = if s.name.trim().is_empty() {
            format!("{}. adatsor", i + 1)
        } else {
            s.name.clone()
        };
        let tr =
            svg.upright(|svg| svg.text(p(x + 26.0, y0 + 0.34 * st.label), &name, st.label, Anchor::Start));
        x = tr.x1 + 16.0;
    }
}

fn series_stroke(st: &Style, i: usize) -> Stroke {
    match i {
        0 => st.main,
        1 => Stroke::dash(st.main.width, "6 3"),
        _ => Stroke::dash(st.main.width, "2 3"),
    }
}

fn marker(svg: &mut Svg, at: P, i: usize) {
    match i {
        0 => svg.dot(at, 3.2),
        1 => svg.hollow(at, 3.0),
        _ => svg.rect(
            &Rect {
                x0: at.x - 3.0,
                y0: at.y - 3.0,
                x1: at.x + 3.0,
                y1: at.y + 3.0,
            },
            &Stroke::solid(0.6),
            "#000",
        ),
    }
}

/// Bar, grouped bar, histogram and line charts over categories.
fn category_chart(spec: &ChartSpec, w: f64, id: &str, d: &mut Drawn) {
    let st = style();
    let n = spec.categories.len();
    let all: Vec<f64> = spec
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .collect();
    let lo = all.iter().copied().fold(0.0_f64, f64::min);
    let hi = all.iter().copied().fold(0.0_f64, f64::max);
    let ax = axis(lo, hi, spec.y_min, spec.y_max, spec.y_step);
    let tick_w = ticks(ax.0, ax.1, ax.2)
        .iter()
        .map(|v| text_metrics(&hu(*v), st.small).0)
        .fold(0.0, f64::max);
    let left = tick_w + 12.0;
    let pw = (w - left - 12.0).max(60.0);
    let ph = (pw * 0.55).clamp(90.0, 300.0);
    let span = (ax.1 - ax.0).max(1e-9);
    let y = |v: f64| -((clampf(v, ax.0, ax.1) - ax.0) / span) * ph;
    let slot = pw / n as f64;
    let svg = &mut d.svg;
    // The drawing's origin is the bottom-left corner of the plot; the margins are added by the viewBox.
    value_axis(svg, &st, spec, ax, pw, &y);
    let base = y(clampf(0.0_f64, ax.0, ax.1));
    svg.line(p(0.0, base), p(pw + 6.0, base), &st.main);
    // A line chart may start above 0; the value axis then shows a break mark (ADR-022 §3).
    if ax.0 > 0.0 {
        svg.polyline(
            &[p(-4.0, -6.0), p(4.0, -9.0), p(-4.0, -12.0), p(4.0, -15.0)],
            &st.thin,
        );
    }

    let drawn = spec.blank != ChartBlank::AxesOnly;
    let hidden = spec.blank == ChartBlank::ValuesHidden;
    let bars = spec.chart != ChartType::Line;
    let series: Vec<_> = match spec.chart {
        ChartType::GroupedBar | ChartType::Line => spec.series.iter().collect(),
        _ => spec.series.iter().take(1).collect(),
    };
    let k = series.len().max(1) as f64;
    let mut alt_items = Vec::new();
    for (ci, cat) in spec.categories.iter().enumerate() {
        let cx = slot * (ci as f64 + 0.5);
        for (si, s) in series.iter().enumerate() {
            let v = s.values[ci];
            if series.len() == 1 {
                alt_items.push(format!("{} {}", plain(cat), hu(v)));
            } else {
                alt_items.push(format!("{} ({}) {}", plain(cat), plain(&s.name), hu(v)));
            }
            if !bars {
                continue;
            }
            let bw = match spec.chart {
                ChartType::Histogram => slot,
                ChartType::GroupedBar => slot * 0.75 / k,
                _ => slot * 0.55,
            };
            let x0 = cx - bw * k / 2.0 + bw * si as f64;
            let (ya, yb) = (base.min(y(v)), base.max(y(v)));
            let r = Rect {
                x0,
                y0: ya,
                x1: x0 + bw,
                y1: yb,
            };
            d.regions.push(HitRegion {
                id: format!("bar:{si}:{ci}"),
                kind: HitKind::Bar,
                path: rect_d(&r),
            });
            if !drawn {
                continue;
            }
            if r.h() > 0.01 {
                fill_region(
                    svg,
                    &format!("{id}-b{si}-{ci}"),
                    &rect_d(&r),
                    &r,
                    fill_of(spec, si),
                );
                svg.rect(&r, &st.thin, "none");
            }
            if spec.value_labels || hidden {
                let above = v >= 0.0;
                // Negative bars: the value sits above the baseline, clear of the category names.
                let ty = if above { ya - 4.0 } else { base - 4.0 };
                value_label(svg, hidden, p(x0 + bw / 2.0, ty), &hu(v), st.small);
            }
        }
    }
    if !bars && drawn {
        for (si, s) in series.iter().enumerate() {
            let pts: Vec<P> = s
                .values
                .iter()
                .enumerate()
                .map(|(ci, v)| p(slot * (ci as f64 + 0.5), y(*v)))
                .collect();
            svg.polyline(&pts, &series_stroke(&st, si));
            for (ci, q) in pts.iter().enumerate() {
                marker(svg, *q, si);
                d.regions.push(HitRegion {
                    id: format!("point:{si}:{ci}"),
                    kind: HitKind::Point,
                    path: format!("M{},{} m-6,0 a6,6 0 1 0 12,0 a6,6 0 1 0 -12,0 Z", c(q.x), c(q.y)),
                });
                if spec.value_labels || hidden {
                    // A box needs more room than digits to stay clear of the point and the line.
                    let lift = if hidden { 10.0 } else { 7.0 };
                    value_label(svg, hidden, p(q.x, q.y - lift), &hu(s.values[ci]), st.small);
                }
            }
        }
    }
    // Category labels: horizontal when they fit, otherwise rotated 45° (never truncated).
    let widest = spec
        .categories
        .iter()
        .map(|t| text_metrics(t, st.small).0)
        .fold(0.0, f64::max);
    let rotate = widest > slot * 0.95;
    let mut bottom = 0.0_f64;
    for (ci, cat) in spec.categories.iter().enumerate() {
        let cx = slot * (ci as f64 + 0.5);
        svg.line(p(cx, 0.0), p(cx, 4.0), &st.thin);
        let r = svg.upright(|svg| {
            if rotate {
                svg.text_rotated(
                    p(cx + 3.0, 10.0 + st.small * 0.6),
                    cat,
                    st.small,
                    Anchor::End,
                    -45.0,
                )
            } else {
                svg.text(p(cx, 6.0 + st.small), cat, st.small, Anchor::Middle)
            }
        });
        bottom = bottom.max(r.y1);
    }
    let mut y_next = bottom.max(st.small + 6.0) + 6.0;
    if !spec.x_title.trim().is_empty() {
        svg.text(
            p(pw, y_next + st.label * 0.8),
            &spec.x_title,
            st.label,
            Anchor::End,
        );
        y_next += st.label + 6.0;
    }
    if spec.legend.unwrap_or(series.len() > 1) && !series.is_empty() {
        legend(svg, &st, spec, id, y_next + 10.0, !bars);
    }
    let what = if spec.y_title.trim().is_empty() {
        String::new()
    } else {
        format!(" ({})", plain(&spec.y_title))
    };
    d.alt = if drawn {
        format!("{}{what}: {}", type_name(spec.chart), list_alt(alt_items))
    } else {
        format!(
            "{} kitöltendő tengelyekkel: {}",
            type_name(spec.chart),
            list_alt(spec.categories.iter().map(|c| plain(c)).collect())
        )
    };
}

fn pie(spec: &ChartSpec, w: f64, id: &str, d: &mut Drawn) {
    let st = style();
    let values = &spec.series[0].values;
    let exact = stats::from_f64_slice(values).unwrap_or_default();
    let angles: Vec<f64> = stats::pie_angles(&exact)
        .unwrap_or_default()
        .iter()
        .map(hm_math_core::eval::rat_to_f64)
        .collect();
    let total: f64 = values.iter().sum();
    let r = (w * 0.28).clamp(40.0, 150.0);
    let ctr = p(0.0, 0.0);
    let svg = &mut d.svg;
    let drawn = spec.blank != ChartBlank::AxesOnly;
    let hidden = spec.blank == ChartBlank::ValuesHidden;
    let mut a0 = -90.0_f64;
    let mut alt_items = Vec::new();
    // Labels avoid each other and the disk (its inscribed square is blocked).
    let mut placer = LabelPlacer::new(None);
    let k = r * 0.7;
    placer.block(Rect {
        x0: ctr.x - k,
        y0: ctr.y - k,
        x1: ctr.x + k,
        y1: ctr.y + k,
    });
    for (i, (deg, cat)) in angles.iter().zip(&spec.categories).enumerate() {
        let a1 = a0 + deg;
        let (s, e) = (
            ctr + P::polar(a0.to_radians()) * r,
            ctr + P::polar(a1.to_radians()) * r,
        );
        let large = u8::from(*deg > 180.0);
        let path = if *deg >= 359.999 {
            format!(
                "M{},{} A{r},{r} 0 1 1 {},{} A{r},{r} 0 1 1 {},{} Z",
                c(ctr.x + r),
                c(ctr.y),
                c(ctr.x - r),
                c(ctr.y),
                c(ctr.x + r),
                c(ctr.y),
                r = c(r)
            )
        } else {
            format!(
                "M{},{} L{},{} A{},{} 0 {large} 1 {},{} Z",
                c(ctr.x),
                c(ctr.y),
                c(s.x),
                c(s.y),
                c(r),
                c(r),
                c(e.x),
                c(e.y)
            )
        };
        d.regions.push(HitRegion {
            id: format!("sector:{i}"),
            kind: HitKind::Sector,
            path: path.clone(),
        });
        let pct = values[i] / total * 100.0;
        let shown = match spec.pie_show {
            PieLabel::Percent => format!("{}%", hu_dec(pct, 1)),
            PieLabel::Angle => format!("{}°", hu_dec(*deg, 1)),
            PieLabel::Value => hu(values[i]),
            PieLabel::None => String::new(),
        };
        alt_items.push(format!(
            "{} {}",
            plain(cat),
            if shown.is_empty() {
                hu(values[i])
            } else {
                shown.clone()
            }
        ));
        if drawn && *deg > 0.0 {
            let ext = Rect {
                x0: ctr.x - r,
                y0: ctr.y - r,
                x1: ctr.x + r,
                y1: ctr.y + r,
            };
            fill_region(svg, &format!("{id}-s{i}"), &path, &ext, fill_of(spec, i));
            if *deg >= 359.999 {
                svg.circle(ctr, r, &st.main, "none");
            } else {
                let arc: Vec<P> = (0..=8)
                    .map(|k| ctr + P::polar((a0 + deg * f64::from(k) / 8.0).to_radians()) * r)
                    .chain([ctr])
                    .collect();
                svg.path(&path, &arc, &st.main, "none");
            }
            let mid = (a0 + deg / 2.0).to_radians();
            let dir = P::polar(mid);
            let text = match (cat.trim().is_empty(), shown.is_empty()) {
                (true, _) => shown.clone(),
                (false, true) => cat.clone(),
                (false, false) => format!("{cat} ({shown})"),
            };
            let (at, gap) = if *deg < 12.0 {
                svg.line(ctr + dir * (r * 0.85), ctr + dir * (r + 8.0), &st.thin);
                (ctr + dir * (r + 8.0), 3.0)
            } else {
                (ctr + dir * r, 5.0)
            };
            if hidden {
                // The category name stays; its value is an empty box ("kék: ▢").
                let prefix = if cat.trim().is_empty() {
                    String::new()
                } else {
                    format!("{cat}:")
                };
                let (w, _) = crate::svg::blank_size(&prefix, st.small);
                // The placer measures text: a run of zeros of the same width stands in for the box.
                let zero = text_metrics("0", st.small).0.max(1.0);
                let stand_in = "0".repeat((w / zero).ceil() as usize);
                let center = placer.place(at, dir, gap, &stand_in, st.small);
                svg.upright(|svg| svg.blank_at(center, &prefix, st.small));
            } else {
                let center = placer.place(at, dir, gap, &text, st.small);
                svg.upright(|svg| svg.text_centered(center, &text, st.small));
            }
        }
        a0 = a1;
    }
    if !drawn {
        svg.circle(ctr, r, &st.main, "none");
        svg.dot(ctr, 2.0);
    }
    d.alt = format!("{}: {}", type_name(ChartType::Pie), list_alt(alt_items));
}

fn scatter(spec: &ChartSpec, w: f64, d: &mut Drawn) {
    let st = style();
    let xs: Vec<f64> = spec.points.iter().map(|q| q[0]).collect();
    let ys: Vec<f64> = spec.points.iter().map(|q| q[1]).collect();
    let span = |v: &[f64]| {
        let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (lo, hi)
    };
    // 5 % padding so no point sits on an axis.
    let pad = |(lo, hi): (f64, f64)| {
        let m = ((hi - lo) * 0.05).max(hi.abs().max(1.0) * 1e-6);
        (lo - m, hi + m)
    };
    let (xl, xh) = pad(span(&xs));
    let (yl, yh) = pad(span(&ys));
    let xa = axis(xl, xh, spec.x_min, spec.x_max, spec.x_step);
    let ya = axis(yl, yh, spec.y_min, spec.y_max, spec.y_step);
    let tick_w = ticks(ya.0, ya.1, ya.2)
        .iter()
        .map(|v| text_metrics(&hu(*v), st.small).0)
        .fold(0.0, f64::max);
    let pw = (w - tick_w - 24.0).max(60.0);
    let ph = (pw * 0.6).clamp(90.0, 320.0);
    let x = |v: f64| (clampf(v, xa.0, xa.1) - xa.0) / (xa.1 - xa.0).max(1e-9) * pw;
    let y = |v: f64| -((clampf(v, ya.0, ya.1) - ya.0) / (ya.1 - ya.0).max(1e-9)) * ph;
    let svg = &mut d.svg;
    value_axis(svg, &st, spec, ya, pw, &y);
    svg.line(p(0.0, 0.0), p(pw + 8.0, 0.0), &st.main);
    vector_arrow(svg, p(pw + 6.0, 0.0), p(pw + 16.0, 0.0), &st.main);
    for v in ticks(xa.0, xa.1, xa.2) {
        let xx = x(v);
        svg.line(p(xx, 0.0), p(xx, 4.0), &st.thin);
        svg.text(p(xx, 6.0 + st.small), &hu(v), st.small, Anchor::Middle);
    }
    // Axis break marks when an axis starts above 0, i.e. a range was cut away (ADR-022 §3).
    if xa.0 > 0.0 {
        svg.polyline(
            &[p(6.0, 4.0), p(9.0, -4.0), p(12.0, 4.0), p(15.0, -4.0)],
            &st.thin,
        );
    }
    if ya.0 > 0.0 {
        svg.polyline(
            &[p(-4.0, -6.0), p(4.0, -9.0), p(-4.0, -12.0), p(4.0, -15.0)],
            &st.thin,
        );
    }
    if !spec.x_title.trim().is_empty() {
        svg.text(
            p(pw + 16.0, 8.0 + st.small + st.label),
            &spec.x_title,
            st.label,
            Anchor::End,
        );
    }
    // A scatter plot has no value labels, so `ValuesHidden` draws it as usual.
    let drawn = spec.blank != ChartBlank::AxesOnly;
    for (i, q) in spec.points.iter().enumerate() {
        let at = p(x(q[0]), y(q[1]));
        d.regions.push(HitRegion {
            id: format!("point:0:{i}"),
            kind: HitKind::Point,
            path: format!(
                "M{},{} m-6,0 a6,6 0 1 0 12,0 a6,6 0 1 0 -12,0 Z",
                c(at.x),
                c(at.y)
            ),
        });
        if drawn {
            svg.dot(at, 3.2);
        }
    }
    let mut alt = format!("{} {} ponttal", type_name(ChartType::Scatter), spec.points.len());
    if !spec.x_title.trim().is_empty() || !spec.y_title.trim().is_empty() {
        let _ = write!(alt, " ({} – {})", plain(&spec.x_title), plain(&spec.y_title));
    }
    d.alt = alt;
}

fn box_plot(spec: &ChartSpec, w: f64, d: &mut Drawn) {
    let st = style();
    let five = if spec.raw.is_empty() {
        spec.five_number.unwrap_or([0.0; 5])
    } else {
        let exact = stats::from_f64_slice(&spec.raw).unwrap_or_default();
        match stats::five_number(&exact) {
            Some(f) => [f.min, f.q1, f.median, f.q3, f.max].map(|v| hm_math_core::eval::rat_to_f64(&v)),
            None => [0.0; 5],
        }
    };
    let ax = axis(five[0], five[4], spec.y_min, spec.y_max, spec.y_step);
    let pw = (w - 30.0).max(60.0);
    let x = |v: f64| (clampf(v, ax.0, ax.1) - ax.0) / (ax.1 - ax.0).max(1e-9) * pw;
    let svg = &mut d.svg;
    svg.line(p(-4.0, 0.0), p(pw + 8.0, 0.0), &st.main);
    vector_arrow(svg, p(pw + 6.0, 0.0), p(pw + 16.0, 0.0), &st.main);
    for v in ticks(ax.0, ax.1, ax.2) {
        let xx = x(v);
        svg.line(p(xx, -3.0), p(xx, 3.0), &st.thin);
        svg.text(p(xx, 6.0 + st.small), &hu(v), st.small, Anchor::Middle);
    }
    if !spec.x_title.trim().is_empty() {
        svg.text(
            p(pw + 16.0, 8.0 + st.small + st.label),
            &spec.x_title,
            st.label,
            Anchor::End,
        );
    }
    let (y0, y1) = (-44.0, -18.0);
    let ym = (y0 + y1) / 2.0;
    let drawn = spec.blank != ChartBlank::AxesOnly;
    let hidden = spec.blank == ChartBlank::ValuesHidden;
    if drawn {
        let [mn, q1, me, q3, mx] = five.map(x);
        svg.line(p(mn, ym), p(q1, ym), &st.main);
        svg.line(p(q3, ym), p(mx, ym), &st.main);
        svg.line(p(mn, y0 + 6.0), p(mn, y1 - 6.0), &st.main);
        svg.line(p(mx, y0 + 6.0), p(mx, y1 - 6.0), &st.main);
        let r = Rect {
            x0: q1,
            y0,
            x1: q3,
            y1,
        };
        svg.rect(&r, &st.main, "#fff");
        svg.line(p(me, y0), p(me, y1), &st.main);
        d.regions.push(HitRegion {
            id: "box".into(),
            kind: HitKind::Region,
            path: rect_d(&r),
        });
        if spec.value_labels || hidden {
            for v in five {
                value_label(svg, hidden, p(x(v), y0 - 5.0), &hu(v), st.small);
            }
        }
    } else {
        svg.include(p(0.0, y0 - 10.0));
    }
    let names = [
        "minimum",
        "alsó kvartilis",
        "medián",
        "felső kvartilis",
        "maximum",
    ];
    d.alt = if drawn {
        format!(
            "{}: {}",
            type_name(ChartType::BoxPlot),
            names
                .iter()
                .zip(five)
                .map(|(n, v)| format!("{n} {}", hu(v)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    } else {
        format!(
            "{} kitöltendő, tengely {}–{}",
            type_name(ChartType::BoxPlot),
            hu(ax.0),
            hu(ax.1)
        )
    };
}
