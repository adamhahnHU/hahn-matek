//! Minimal print-safe SVG writer.
//!
//! Markup rules (shared by every builder, enforced by the snapshot suite):
//! - every shape element (`line path circle ellipse rect polygon polyline`) carries explicit `stroke` and
//!   `stroke-width` attributes (fill-only dots and the white background use `stroke`/`stroke-width` too);
//! - colors are `#000`, `#fff` and the single grid grey [`GRID`]; no CSS classes, `style`, filters, opacity or `<pattern>`;
//! - text is `<text>` with the Libertinus font stack, `fill="#000"`, XML-escaped content; single-letter variables are
//!   italic, `_x` / `_{…}` renders a subscript and `^x` / `^{…}` a superscript via `<tspan baseline-shift>`;
//! - the `viewBox` is the bounding box of everything drawn (text extents estimated) plus a margin.

use std::fmt::Write as _;

use crate::geom::{P, Rect, p};
use crate::num::c;

pub const FONT: &str = "Libertinus Serif, 'Times New Roman', serif";
pub const INK: &str = "#000";
pub const PAPER: &str = "#fff";
/// The only non-black/white color: light but solid grid lines.
pub const GRID: &str = "#a6a6a6";

/// Default label font size (px).
pub const LABEL: f64 = 15.0;
/// Small labels (tick values).
pub const SMALL: f64 = 12.0;

#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    pub color: &'static str,
    pub width: f64,
    pub dash: Option<&'static str>,
}

impl Stroke {
    pub const fn solid(width: f64) -> Stroke {
        Stroke {
            color: INK,
            width,
            dash: None,
        }
    }
    pub const fn dashed(width: f64) -> Stroke {
        Stroke {
            color: INK,
            width,
            dash: Some("5 3"),
        }
    }
    pub const fn dash(width: f64, pattern: &'static str) -> Stroke {
        Stroke {
            color: INK,
            width,
            dash: Some(pattern),
        }
    }
}

/// Main outline (triangle sides, visible edges, set boundaries).
pub const MAIN: Stroke = Stroke::solid(1.6);
/// Thin auxiliary lines (medians, radii, diagonals).
pub const THIN: Stroke = Stroke::solid(1.0);
/// Hidden edges / auxiliary dashed lines.
pub const HIDDEN: Stroke = Stroke::dashed(1.1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Base,
    Sub,
    Sup,
}

/// A line drawn over a span (rich labels, ADR-021 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Over {
    None,
    /// `\vec{a}`, `\overrightarrow{AB}`: a line with a small arrowhead.
    Arrow,
    /// `\overline{AB}` and the vinculum of `\sqrt{…}`.
    Bar,
}

#[derive(Debug, Clone, PartialEq)]
struct Span {
    text: String,
    italic: bool,
    script: Script,
    over: Over,
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// Splits a chunk into letter runs / other runs and decides italics: a run of exactly one letter (except `π`) or
/// an all-uppercase Latin run of up to 4 letters (point names like `AB`) is italic; words (`cm`, `sin`, `lg`) are upright.
fn push_chunk(out: &mut Vec<Span>, chunk: &str, script: Script) {
    push_chunk_over(out, chunk, script, Over::None);
}

fn push_chunk_over(out: &mut Vec<Span>, chunk: &str, script: Script, over: Over) {
    let mut run = String::new();
    let mut run_is_letter = false;
    // Text before the current run, to recognise a unit after a number ("30 m", "2 l"): upright, not a variable.
    let mut before = String::new();
    let flush = |out: &mut Vec<Span>, run: &mut String, letter: bool, before: &mut String| {
        if run.is_empty() {
            return;
        }
        let n = run.chars().count();
        let after_number = {
            let t = before.trim_end_matches(' ');
            (t.len() < before.len() && t.ends_with(|ch: char| ch.is_ascii_digit())) || t.ends_with('°')
        };
        let italic = letter
            && !after_number
            && ((n == 1 && run != "π") || (n <= 4 && run.chars().all(|ch| ch.is_ascii_uppercase())));
        before.push_str(run);
        if let Some(last) = out.last_mut()
            && last.italic == italic
            && last.script == script
            && last.over == over
            && over == Over::None
        {
            last.text.push_str(run);
        } else {
            out.push(Span {
                text: std::mem::take(run),
                italic,
                script,
                over,
            });
        }
        run.clear();
    };
    for ch in chunk.chars() {
        let is_letter = ch.is_alphabetic();
        if !run.is_empty() && is_letter != run_is_letter {
            flush(out, &mut run, run_is_letter, &mut before);
        }
        run_is_letter = is_letter;
        run.push(ch);
    }
    flush(out, &mut run, run_is_letter, &mut before);
}

fn parse_label(s: &str) -> Vec<Span> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut base = String::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\'
            && let Some((cmd, arg, next)) = command_at(&chars, i)
        {
            let decorated = match cmd.as_str() {
                "vec" | "overrightarrow" => Some(("", Over::Arrow)),
                "overline" => Some(("", Over::Bar)),
                "sqrt" => Some(("√", Over::Bar)),
                _ => None,
            };
            if let Some((sign, over)) = decorated {
                push_chunk(&mut out, &std::mem::take(&mut base), Script::Base);
                push_chunk(&mut out, sign, Script::Base);
                push_chunk_over(&mut out, &arg, Script::Base, over);
                i = next;
                continue;
            }
        }
        if ch == '^'
            && let Some(next) = degree_at(&chars, i)
        {
            base.push('°');
            i = next;
            continue;
        }
        if (ch == '_' || ch == '^') && i + 1 < chars.len() {
            let script = if ch == '_' { Script::Sub } else { Script::Sup };
            let (content, next) = if chars[i + 1] == '{' {
                match chars[i + 2..].iter().position(|&c| c == '}') {
                    Some(end) => (chars[i + 2..i + 2 + end].iter().collect::<String>(), i + 3 + end),
                    None => (String::new(), i),
                }
            } else {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_alphanumeric() {
                    j += 1;
                }
                (chars[i + 1..j].iter().collect::<String>(), j)
            };
            if !content.is_empty() {
                push_chunk(&mut out, &std::mem::take(&mut base), Script::Base);
                push_chunk(&mut out, &content, script);
                i = next;
                continue;
            }
        }
        base.push(ch);
        i += 1;
    }
    push_chunk(&mut out, &base, Script::Base);
    out
}

/// `\name{arg}` starting at `i` (letters only in the name, no nesting in the argument): `(name, arg, index after)`.
fn command_at(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let mut j = i + 1;
    while j < chars.len() && chars[j].is_ascii_alphabetic() {
        j += 1;
    }
    if j == i + 1 || chars.get(j) != Some(&'{') {
        return None;
    }
    let end = chars[j + 1..].iter().position(|&c| c == '}')? + j + 1;
    let arg: String = chars[j + 1..end].iter().collect();
    if arg.contains('{') {
        return None;
    }
    Some((chars[i + 1..j].iter().collect(), arg, end + 1))
}

/// `^\circ` or `^{\circ}` at `i` (the degree sign): index after it.
fn degree_at(chars: &[char], i: usize) -> Option<usize> {
    let rest: String = chars[i..chars.len().min(i + 10)].iter().collect();
    if rest.starts_with("^{\\circ}") {
        Some(i + 9)
    } else if rest.starts_with("^\\circ") {
        Some(i + 6)
    } else {
        None
    }
}

/// The label as plain text (markup removed), for alt texts.
pub fn plain(s: &str) -> String {
    parse_label(s).into_iter().map(|sp| sp.text).collect()
}

fn char_w(ch: char) -> f64 {
    match ch {
        'i' | 'l' | 'j' | '.' | ',' | ';' | ':' | '|' | '\'' | '!' | '(' | ')' | '[' | ']' | ' ' | 'f'
        | 't' => 0.32,
        'm' | 'w' | 'M' | 'W' => 0.82,
        c if c.is_uppercase() => 0.68,
        '−' | '+' | '=' | '<' | '>' | '≤' | '≥' | '·' => 0.62,
        _ => 0.52,
    }
}

/// Estimated rendered size `(width, ascent, descent)` of a label at `size` px.
pub fn text_metrics(label: &str, size: f64) -> (f64, f64, f64) {
    let mut w = 0.0;
    let mut asc: f64 = 0.70 * size;
    let mut desc: f64 = 0.22 * size;
    for sp in parse_label(label) {
        let k = if sp.script == Script::Base { 1.0 } else { 0.7 };
        w += sp.text.chars().map(char_w).sum::<f64>() * size * k;
        match sp.script {
            Script::Sub => desc = desc.max(0.42 * size),
            Script::Sup => asc = asc.max(0.95 * size),
            Script::Base => {}
        }
        if sp.over != Over::None {
            asc = asc.max(1.0 * size);
        }
    }
    (w, asc, desc)
}

/// Estimated bounding box of a label drawn at baseline position `pos`.
pub fn text_rect(pos: P, label: &str, size: f64, anchor: Anchor) -> Rect {
    let (w, asc, desc) = text_metrics(label, size);
    let x0 = match anchor {
        Anchor::Start => pos.x,
        Anchor::Middle => pos.x - w / 2.0,
        Anchor::End => pos.x - w,
    };
    Rect {
        x0,
        y0: pos.y - asc,
        x1: x0 + w,
        y1: pos.y + desc,
    }
}

/// Baseline position that visually centers a label (anchor middle) on `center`.
pub fn baseline_for_center(center: P, size: f64) -> P {
    p(center.x, center.y + 0.34 * size)
}

#[derive(Default)]
pub struct Svg {
    body: String,
    defs: String,
    bb: Option<Rect>,
    /// While set, labels print as plain upright text (category and series names, not mathematics).
    upright: bool,
}

fn sa(s: &Stroke) -> String {
    let mut o = format!(r#" stroke="{}" stroke-width="{}""#, s.color, c(s.width));
    if let Some(d) = s.dash {
        let _ = write!(o, r#" stroke-dasharray="{d}""#);
    }
    o
}

fn pts_attr(pts: &[P]) -> String {
    pts.iter()
        .map(|q| format!("{},{}", c(q.x), c(q.y)))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Svg {
    pub fn new() -> Svg {
        Svg::default()
    }

    pub fn include(&mut self, q: P) {
        let r = self.bb.get_or_insert_with(Rect::empty);
        r.include(q);
    }

    pub fn include_rect(&mut self, r: &Rect) {
        let b = self.bb.get_or_insert_with(Rect::empty);
        b.union(r);
    }

    fn include_stroked(&mut self, pts: &[P], width: f64) {
        for q in pts {
            self.include_rect(
                &Rect {
                    x0: q.x,
                    y0: q.y,
                    x1: q.x,
                    y1: q.y,
                }
                .inflate(width / 2.0),
            );
        }
    }

    pub fn line(&mut self, a: P, b: P, s: &Stroke) {
        self.include_stroked(&[a, b], s.width);
        let _ = writeln!(
            self.body,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}" fill="none"{}/>"#,
            c(a.x),
            c(a.y),
            c(b.x),
            c(b.y),
            sa(s)
        );
    }

    pub fn polyline(&mut self, pts: &[P], s: &Stroke) {
        if pts.len() < 2 {
            return;
        }
        self.include_stroked(pts, s.width);
        let _ = writeln!(
            self.body,
            r#"<polyline points="{}" fill="none"{} stroke-linejoin="round" stroke-linecap="round"/>"#,
            pts_attr(pts),
            sa(s)
        );
    }

    pub fn polygon(&mut self, pts: &[P], s: &Stroke, fill: &str) {
        self.include_stroked(pts, s.width);
        let _ = writeln!(
            self.body,
            r#"<polygon points="{}" fill="{fill}"{} stroke-linejoin="round"/>"#,
            pts_attr(pts),
            sa(s)
        );
    }

    pub fn circle(&mut self, ctr: P, r: f64, s: &Stroke, fill: &str) {
        self.include_rect(
            &Rect {
                x0: ctr.x - r,
                y0: ctr.y - r,
                x1: ctr.x + r,
                y1: ctr.y + r,
            }
            .inflate(s.width / 2.0),
        );
        let _ = writeln!(
            self.body,
            r#"<circle cx="{}" cy="{}" r="{}" fill="{fill}"{}/>"#,
            c(ctr.x),
            c(ctr.y),
            c(r),
            sa(s)
        );
    }

    pub fn ellipse(&mut self, ctr: P, rx: f64, ry: f64, s: &Stroke, fill: &str) {
        self.include_rect(
            &Rect {
                x0: ctr.x - rx,
                y0: ctr.y - ry,
                x1: ctr.x + rx,
                y1: ctr.y + ry,
            }
            .inflate(s.width),
        );
        let _ = writeln!(
            self.body,
            r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{fill}"{}/>"#,
            c(ctr.x),
            c(ctr.y),
            c(rx),
            c(ry),
            sa(s)
        );
    }

    pub fn rect(&mut self, r: &Rect, s: &Stroke, fill: &str) {
        self.include_rect(&r.inflate(s.width / 2.0));
        let _ = writeln!(
            self.body,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{fill}"{}/>"#,
            c(r.x0),
            c(r.y0),
            c(r.w()),
            c(r.h()),
            sa(s)
        );
    }

    /// A white box (no visible stroke) behind text that sits on hatching.
    pub fn knockout(&mut self, r: &Rect) {
        let _ = writeln!(
            self.body,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{PAPER}" stroke="none" stroke-width="0"/>"#,
            c(r.x0),
            c(r.y0),
            c(r.w()),
            c(r.h())
        );
    }

    /// Path with explicit data; `extent` points are included in the viewBox.
    pub fn path(&mut self, d: &str, extent: &[P], s: &Stroke, fill: &str) {
        self.include_stroked(extent, s.width);
        let _ = writeln!(
            self.body,
            r#"<path d="{d}" fill="{fill}"{} stroke-linecap="round"/>"#,
            sa(s)
        );
    }

    /// Filled black dot.
    pub fn dot(&mut self, ctr: P, r: f64) {
        self.circle(ctr, r, &Stroke::solid(0.6), INK);
    }

    /// Open (hollow) endpoint circle: white fill, black stroke.
    pub fn hollow(&mut self, ctr: P, r: f64) {
        self.circle(ctr, r, &Stroke::solid(1.5), PAPER);
    }

    /// Filled arrowhead with its tip at `tip`, pointing along `dir`.
    pub fn arrow(&mut self, tip: P, dir: P, len: f64, half: f64) {
        let d = dir.norm();
        let base = tip - d * len;
        let n = d.perp() * half;
        self.polygon(&[tip, base + n, base - n], &Stroke::solid(0.8), INK);
    }

    /// Circular arc around `ctr` from angle `a0` sweeping by `delta` (radians, screen orientation; positive = clockwise).
    pub fn arc(&mut self, ctr: P, r: f64, a0: f64, delta: f64, s: &Stroke) {
        let start = ctr + P::polar(a0) * r;
        let end = ctr + P::polar(a0 + delta) * r;
        let large = u8::from(delta.abs() > std::f64::consts::PI);
        let sweep = u8::from(delta > 0.0);
        let d = format!(
            "M{},{} A{},{} 0 {large} {sweep} {},{}",
            c(start.x),
            c(start.y),
            c(r),
            c(r),
            c(end.x),
            c(end.y)
        );
        let ext: Vec<P> = (0..=8)
            .map(|k| ctr + P::polar(a0 + delta * f64::from(k) / 8.0) * r)
            .collect();
        self.path(&d, &ext, s, "none");
    }

    /// Text with baseline at `pos`. Returns the estimated extent.
    pub fn text(&mut self, pos: P, label: &str, size: f64, anchor: Anchor) -> Rect {
        let rect = text_rect(pos, label, size, anchor);
        if label.trim().is_empty() {
            return rect;
        }
        self.include_rect(&rect);
        let anchor_s = match anchor {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        };
        let _ = write!(
            self.body,
            r##"<text x="{}" y="{}" font-family="{FONT}" font-size="{}" text-anchor="{anchor_s}" fill="#000">"##,
            c(pos.x),
            c(pos.y),
            c(size)
        );
        let spans = if self.upright {
            vec![Span {
                text: label.to_owned(),
                italic: false,
                script: Script::Base,
                over: Over::None,
            }]
        } else {
            parse_label(label)
        };
        let (w_all, _, _) = text_metrics(label, size);
        let mut x = match anchor {
            Anchor::Start => pos.x,
            Anchor::Middle => pos.x - w_all / 2.0,
            Anchor::End => pos.x - w_all,
        };
        let mut overs: Vec<(f64, f64, Over)> = Vec::new();
        for sp in spans {
            let k = if sp.script == Script::Base { 1.0 } else { 0.7 };
            let w = sp.text.chars().map(char_w).sum::<f64>() * size * k;
            if sp.over != Over::None {
                overs.push((x, x + w, sp.over));
            }
            x += w;
            let t = escape(&sp.text);
            let mut attrs = String::new();
            match sp.script {
                Script::Sub => {
                    let _ = write!(attrs, r#" baseline-shift="sub" font-size="{}""#, c(size * 0.7));
                }
                Script::Sup => {
                    let _ = write!(attrs, r#" baseline-shift="super" font-size="{}""#, c(size * 0.7));
                }
                Script::Base => {}
            }
            if sp.italic {
                attrs.push_str(r#" font-style="italic""#);
            }
            if attrs.is_empty() {
                self.body.push_str(&t);
            } else {
                let _ = write!(self.body, "<tspan{attrs}>{t}</tspan>");
            }
        }
        self.body.push_str("</text>\n");
        let y = pos.y - 0.86 * size;
        for (x0, x1, over) in overs {
            let (a, b) = (
                p(x0 + 0.06 * size, y),
                p(x1.max(x0 + 0.4 * size) - 0.02 * size, y),
            );
            self.line(a, b, &Stroke::solid(0.07 * size));
            if over == Over::Arrow {
                let h = 0.16 * size;
                self.polyline(
                    &[p(b.x - h, y - h * 0.7), b, p(b.x - h, y + h * 0.7)],
                    &Stroke::solid(0.07 * size),
                );
            }
        }
        rect
    }

    /// Text with baseline at `pos`, rotated by `deg` degrees around `pos` (negative = counter-clockwise; used for
    /// long category names). Returns the extent of the rotated box.
    pub fn text_rotated(&mut self, pos: P, label: &str, size: f64, anchor: Anchor, deg: f64) -> Rect {
        let r = text_rect(pos, label, size, anchor);
        let (sn, cs) = deg.to_radians().sin_cos();
        let rot = |q: P| {
            let d = q - pos;
            p(pos.x + d.x * cs - d.y * sn, pos.y + d.x * sn + d.y * cs)
        };
        let mut out = Rect::empty();
        for q in [p(r.x0, r.y0), p(r.x1, r.y0), p(r.x0, r.y1), p(r.x1, r.y1)] {
            out.include(rot(q));
        }
        if label.trim().is_empty() {
            return out;
        }
        self.include_rect(&out);
        let start = self.body.len();
        self.text(pos, label, size, anchor);
        // Insert the transform into the `<text` element just written (its own extent was replaced above).
        let transform = format!(r#" transform="rotate({} {} {})""#, c(deg), c(pos.x), c(pos.y));
        self.body.insert_str(start + "<text".len(), &transform);
        out
    }

    /// Runs `f` with labels printed as plain upright text (names such as "A bolt", "matematika").
    pub fn upright<R>(&mut self, f: impl FnOnce(&mut Svg) -> R) -> R {
        let old = std::mem::replace(&mut self.upright, true);
        let r = f(self);
        self.upright = old;
        r
    }

    /// Text visually centered on `center`.
    pub fn text_centered(&mut self, center: P, label: &str, size: f64) -> Rect {
        self.text(baseline_for_center(center, size), label, size, Anchor::Middle)
    }

    /// Places a label next to `at`, pushed along `dir` so that its estimated box keeps a `gap` from `at`.
    pub fn label_toward(&mut self, at: P, dir: P, gap: f64, label: &str, size: f64) -> Rect {
        let center = label_center(at, dir, gap, label, size);
        self.text_centered(center, label, size)
    }

    /// A fill-in blank placed like [`Svg::label_toward`]: the label's name part (`c =` of `c = 10 cm`, nothing for
    /// `α`) followed by an empty box the student writes into.
    pub fn blank_toward(&mut self, at: P, dir: P, gap: f64, label: &str, size: f64) -> Rect {
        let prefix = blank_prefix(label);
        let (w, h) = blank_size(prefix, size);
        let d = dir.norm();
        let reach = (w / 2.0) * d.x.abs() + (h / 2.0) * d.y.abs();
        let center = at + d * (gap + reach);
        self.blank_at(center, prefix, size)
    }

    /// A fill-in blank (optional `prefix` text + empty box) visually centered on `center`.
    pub fn blank_at(&mut self, center: P, prefix: &str, size: f64) -> Rect {
        let (w, h) = blank_size(prefix, size);
        let x0 = center.x - w / 2.0;
        if !prefix.is_empty() {
            self.text(
                baseline_for_center(p(x0, center.y), size),
                prefix,
                size,
                Anchor::Start,
            );
        }
        let r = Rect {
            x0: x0 + w - size * BLANK_W,
            y0: center.y - h / 2.0,
            x1: x0 + w,
            y1: center.y + h / 2.0,
        };
        self.rect(&r, &THIN, PAPER);
        Rect { x0, ..r }
    }

    pub fn defs(&mut self, s: &str) {
        self.defs.push_str(s);
    }

    pub fn raw(&mut self, s: &str) {
        self.body.push_str(s);
    }

    /// Finalizes the document. The viewBox is the integer-rounded bounding box plus `margin`.
    pub fn finish(self, margin: f64) -> (String, f64, f64) {
        let bb = self
            .bb
            .unwrap_or(Rect {
                x0: 0.0,
                y0: 0.0,
                x1: 10.0,
                y1: 10.0,
            })
            .inflate(margin);
        let x0 = bb.x0.floor();
        let y0 = bb.y0.floor();
        let w = (bb.x1.ceil() - x0).max(1.0);
        let h = (bb.y1.ceil() - y0).max(1.0);
        let mut o = String::new();
        let _ = writeln!(
            o,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}px" height="{}px" viewBox="{} {} {} {}">"#,
            c(w),
            c(h),
            c(x0),
            c(y0),
            c(w),
            c(h)
        );
        let _ = writeln!(
            o,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{PAPER}" stroke="none" stroke-width="0"/>"#,
            c(x0),
            c(y0),
            c(w),
            c(h)
        );
        if !self.defs.is_empty() {
            let _ = writeln!(o, "<defs>\n{}</defs>", self.defs);
        }
        o.push_str(&self.body);
        o.push_str("</svg>\n");
        (o, w, h)
    }
}

/// Fill-in box size relative to the label font size.
const BLANK_W: f64 = 2.4;
const BLANK_H: f64 = 1.35;

/// Total `(width, height)` of a fill-in blank with its name prefix.
pub fn blank_size(prefix: &str, size: f64) -> (f64, f64) {
    let pw = if prefix.is_empty() {
        0.0
    } else {
        text_metrics(prefix, size).0 + size * 0.3
    };
    (pw + size * BLANK_W, size * BLANK_H)
}

/// The name part of a label whose value is left blank: `c = 10 cm` → `c =`; `α` → `` (box only).
pub fn blank_prefix(label: &str) -> &str {
    match label.find('=') {
        Some(i) => label[..=i].trim(),
        None => "",
    }
}

/// Center point for a label placed next to `at` along `dir` with a clearance `gap`.
pub fn label_center(at: P, dir: P, gap: f64, label: &str, size: f64) -> P {
    let d = dir.norm();
    let (w, asc, desc) = text_metrics(label, size);
    let hh = (asc + desc) / 2.0;
    // Distance from the box center to its edge along `d` (support function of the box).
    let reach = (w / 2.0) * d.x.abs() + hh * d.y.abs();
    at + d * (gap + reach)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_markup() {
        let s = parse_label("m_a");
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].script, Script::Sub);
        let s = parse_label("c = 10 cm");
        assert!(s[0].italic);
        assert!(s.iter().any(|sp| sp.text.contains("cm") && !sp.italic));
        assert_eq!(plain("log_{2} x"), "log2 x");
        assert_eq!(escape("a<b & c"), "a&lt;b &amp; c");
    }
}
