//! E. Számegyenes és intervallumok.

use crate::geom::p;
use crate::num::hu;
use crate::spec::is_blank;
use crate::svg::{Anchor, LABEL, SMALL, Stroke, Svg, blank_prefix, blank_size, plain, text_rect};
use crate::{DiagramError, Endpoint, IntervalSpec, NumberLineBlank, NumberLineSpec, RenderedDiagram};

const MAX_TICKS: f64 = 200.0;
const MAX_INTERVALS: usize = 4;
const MAX_POINTS: usize = 12;

/// The tick at value `v` is a fill-in blank (`tick:<value>` in `blank_labels`).
fn blank_tick(spec: &NumberLineSpec, v: f64) -> bool {
    spec.blank_labels.iter().flatten().any(|id| {
        id.trim()
            .strip_prefix("tick:")
            .and_then(|n| n.trim().replace(',', ".").parse::<f64>().ok())
            .is_some_and(|n| (n - v).abs() < 1e-9 * v.abs().max(1.0))
    })
}

fn validate(spec: &NumberLineSpec) -> Result<(), DiagramError> {
    let ok = spec.min.is_finite()
        && spec.max.is_finite()
        && spec.step.is_finite()
        && spec.max > spec.min
        && spec.step > 0.0
        && (spec.max - spec.min) / spec.step <= MAX_TICKS;
    if !ok {
        return Err(DiagramError::InvalidRange);
    }
    if spec.intervals.len() > MAX_INTERVALS || spec.points.len() > MAX_POINTS {
        return Err(DiagramError::InvalidCount);
    }
    if spec.points.iter().any(|pt| !pt.value.is_finite()) {
        return Err(DiagramError::InvalidDimension);
    }
    // A marked point off the axis would silently disappear from the student's sheet.
    if spec
        .points
        .iter()
        .any(|pt| pt.value < spec.min || pt.value > spec.max)
    {
        return Err(DiagramError::InvalidRange);
    }
    for iv in &spec.intervals {
        let ends = [iv.from, iv.to];
        if ends.iter().flatten().any(|e| !e.value.is_finite()) {
            return Err(DiagramError::InvalidDimension);
        }
        if let (Some(a), Some(b)) = (iv.from, iv.to)
            && a.value > b.value
        {
            return Err(DiagramError::InvalidRange);
        }
    }
    Ok(())
}

/// Hungarian interval notation: `[a; b]`, `]a; b[`, `]−∞; b]`.
pub fn interval_notation(iv: &IntervalSpec) -> String {
    let left = match iv.from {
        Some(Endpoint { value, closed: true }) => format!("[{}", hu(value)),
        Some(Endpoint { value, closed: false }) => format!("]{}", hu(value)),
        None => "]−∞".to_owned(),
    };
    let right = match iv.to {
        Some(Endpoint { value, closed: true }) => format!("{}]", hu(value)),
        Some(Endpoint { value, closed: false }) => format!("{}[", hu(value)),
        None => "∞[".to_owned(),
    };
    format!("{left}; {right}")
}

pub fn render(spec: &NumberLineSpec) -> Result<RenderedDiagram, DiagramError> {
    validate(spec)?;
    let n_steps = ((spec.max - spec.min) / spec.step).round().max(1.0);
    let px = (560.0 / n_steps).clamp(14.0, 60.0);
    let scale = px / spec.step;
    let x = |v: f64| (v - spec.min) * scale;
    let w = x(spec.max);
    let left_end = -16.0;
    let right_tip = w + 24.0;
    let mut svg = Svg::new();

    // Axis.
    svg.line(p(left_end, 0.0), p(right_tip - 4.0, 0.0), &Stroke::solid(1.3));
    svg.arrow(p(right_tip, 0.0), p(1.0, 0.0), 10.0, 4.0);

    let every = i64::from(spec.label_every.max(1));
    let i0 = (spec.min / spec.step - 1e-9).ceil() as i64;
    let i1 = (spec.max / spec.step + 1e-9).floor() as i64;
    for i in i0..=i1 {
        let v = i as f64 * spec.step;
        let sx = x(v);
        let labelled = i.rem_euclid(every) == 0;
        let half = if labelled { 5.0 } else { 3.5 };
        svg.line(p(sx, -half), p(sx, half), &Stroke::solid(1.0));
        if blank_tick(spec, v) {
            svg.blank_at(p(sx, 17.0), "", SMALL + 1.0);
        } else if labelled {
            svg.text(p(sx, 21.0), &hu(v), SMALL + 1.0, Anchor::Middle);
        }
    }

    // Intervals: thick bars above the axis, one row each (rows 18 px apart). Labelled points lift all rows.
    let axis_only = spec.blank == NumberLineBlank::AxisOnly;
    let lift = if !axis_only && spec.points.iter().any(|pt| !pt.label.trim().is_empty()) {
        18.0
    } else {
        0.0
    };
    let levels = [-16.0 - lift, -34.0 - lift, -52.0 - lift, -70.0 - lift];
    let shown: &[IntervalSpec] = if axis_only { &[] } else { &spec.intervals };
    let bar = Stroke::solid(3.5);
    let guide = Stroke::dash(0.8, "2 2");
    let mut captions = Vec::new();
    for (k, iv) in shown.iter().enumerate() {
        let y = levels[k];
        let clamp = |v: f64| v.clamp(spec.min, spec.max);
        let from_x = iv.from.map_or(left_end, |e| {
            if e.value < spec.min {
                left_end
            } else {
                x(clamp(e.value))
            }
        });
        let to_x = iv.to.map_or(right_tip, |e| {
            if e.value > spec.max {
                right_tip
            } else {
                x(clamp(e.value))
            }
        });
        let left_open_end = iv.from.is_none_or(|e| e.value < spec.min);
        let right_open_end = iv.to.is_none_or(|e| e.value > spec.max);
        let a = if left_open_end { from_x + 9.0 } else { from_x };
        let b = if right_open_end { to_x - 9.0 } else { to_x };
        if b > a {
            svg.line(p(a, y), p(b, y), &bar);
        }
        if left_open_end {
            svg.arrow(p(from_x, y), p(-1.0, 0.0), 11.0, 5.0);
        }
        if right_open_end {
            svg.arrow(p(to_x, y), p(1.0, 0.0), 11.0, 5.0);
        }
        for e in [iv.from, iv.to].into_iter().flatten() {
            if e.value < spec.min || e.value > spec.max {
                continue;
            }
            let ex = x(e.value);
            svg.line(p(ex, y + 5.0), p(ex, -1.0), &guide);
            if e.closed {
                svg.dot(p(ex, y), 4.5);
            } else {
                svg.hollow(p(ex, y), 4.5);
            }
        }
        let caption = iv.label.trim();
        if is_blank(spec.blank_labels.as_ref(), &format!("interval:{k}")) {
            let prefix = blank_prefix(caption);
            let (w, _) = blank_size(prefix, LABEL);
            svg.blank_at(p(right_tip + 12.0 + w / 2.0, y), prefix, LABEL);
        } else if !caption.is_empty() {
            svg.text(p(right_tip + 12.0, y + 5.0), caption, LABEL, Anchor::Start);
        }
        captions.push(interval_notation(iv));
    }

    // Single marked points sit on the axis; their labels go above, on a white patch.
    let mut point_alts = Vec::new();
    if !axis_only {
        for pt in &spec.points {
            if pt.value < spec.min || pt.value > spec.max {
                continue;
            }
            let ctr = p(x(pt.value), 0.0);
            let label = pt.label.trim();
            if !label.is_empty() {
                let pos = crate::svg::baseline_for_center(p(ctr.x, -17.0), LABEL);
                svg.knockout(&text_rect(pos, label, LABEL, Anchor::Middle).inflate(2.0));
                svg.text(pos, label, LABEL, Anchor::Middle);
            }
            if pt.closed {
                svg.dot(ctr, 4.5);
            } else {
                svg.hollow(ctr, 4.5);
            }
            let name = if label.is_empty() {
                String::new()
            } else {
                format!("{} = ", plain(label))
            };
            point_alts.push(format!("{name}{}", hu(pt.value)));
        }
    }

    let alt = if captions.is_empty() && point_alts.is_empty() {
        format!("Számegyenes {} és {} között", hu(spec.min), hu(spec.max))
    } else {
        let mut labels: Vec<String> = shown
            .iter()
            .zip(&captions)
            .map(|(iv, n)| {
                if iv.label.trim().is_empty() {
                    n.clone()
                } else {
                    format!("{} ({n})", plain(iv.label.trim()))
                }
            })
            .collect();
        if !point_alts.is_empty() {
            labels.push(format!("pontok: {}", point_alts.join("; ")));
        }
        format!("Számegyenes: {}", labels.join(" és "))
    };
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
    fn notation() {
        let iv = IntervalSpec {
            from: Some(Endpoint {
                value: -2.0,
                closed: true,
            }),
            to: Some(Endpoint {
                value: 2.5,
                closed: false,
            }),
            label: String::new(),
        };
        assert_eq!(interval_notation(&iv), "[−2; 2,5[");
        let iv = IntervalSpec {
            from: None,
            to: Some(Endpoint {
                value: 5.0,
                closed: true,
            }),
            label: String::new(),
        };
        assert_eq!(interval_notation(&iv), "]−∞; 5]");
    }
}
