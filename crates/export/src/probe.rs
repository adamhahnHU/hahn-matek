//! Layout probes: compile tiny documents and inspect glyph positions in the laid-out frames.

use typst::foundations::Datetime;
use typst::layout::{Frame, FrameItem, Point};
use typst_layout::PagedDocument;

use crate::world::ExamWorld;

#[derive(Debug, Clone)]
pub(crate) struct PlacedGlyph {
    pub ch: String,
    pub x: f64,
    pub advance: f64,
    pub family: String,
}

pub(crate) fn layout(markup: &str) -> PagedDocument {
    let world = ExamWorld::new(
        markup.to_string(),
        vec![],
        Datetime::from_ymd(2026, 1, 1).unwrap(),
    )
    .unwrap();
    let res = typst::compile::<PagedDocument>(&world);
    match res.output {
        Ok(doc) => doc,
        Err(e) => panic!(
            "compile failed: {:?}",
            e.iter().map(|d| d.message.to_string()).collect::<Vec<_>>()
        ),
    }
}

fn walk(frame: &Frame, origin: Point, out: &mut Vec<PlacedGlyph>) {
    for (pos, item) in frame.items() {
        let p = origin + *pos;
        match item {
            FrameItem::Group(g) => {
                let t = g.transform;
                walk(&g.frame, Point::new(p.x + t.tx, p.y + t.ty), out)
            }
            FrameItem::Text(t) => {
                let mut x = p.x.to_pt();
                let size = t.size.to_pt();
                for g in &t.glyphs {
                    let ch = t.text[g.range()].to_string();
                    let adv = g.x_advance.get() * size;
                    out.push(PlacedGlyph {
                        ch,
                        x: x + g.x_offset.get() * size,
                        advance: adv,
                        family: t.font.font().info().family.clone(),
                    });
                    x += adv;
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn glyphs(markup: &str) -> Vec<PlacedGlyph> {
    let doc = layout(markup);
    let mut out = Vec::new();
    for page in doc.pages() {
        walk(&page.frame, Point::zero(), &mut out);
    }
    out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    out
}

/// Gaps between consecutive glyphs: next.x − (cur.x + cur.advance), in pt.
pub(crate) fn gaps(g: &[PlacedGlyph]) -> Vec<f64> {
    g.windows(2).map(|w| w[1].x - (w[0].x + w[0].advance)).collect()
}

const PRE: &str = "#set page(width: auto, height: auto, margin: 0pt)\n#set text(font: \"Libertinus Serif\", size: 11pt, lang: \"hu\")\n#show math.equation: set text(font: \"New Computer Modern Math\")\n";

pub(crate) fn math_glyphs(src: &str) -> Vec<PlacedGlyph> {
    math(src)
}

fn math(src: &str) -> Vec<PlacedGlyph> {
    glyphs(&format!("{PRE}${src}$"))
}

fn assert_tight(src: &str, from: usize, to: usize) {
    let g = math(src);
    for (i, gap) in gaps(&g).iter().enumerate().skip(from).take(to - from) {
        assert!(gap.abs() < 0.01, "{src}: gap {i} = {gap:.3} pt in {g:?}");
    }
    assert!(
        g.iter().all(|g| g.family == "New Computer Modern Math"),
        "{src}: {g:?}"
    );
}

/// ADR-004 pitfall, pinned down: a bare comma between digits gets punctuation spacing (≈ 1/6 em after it),
/// whereas a math-string comma written directly between the digits (`3","5`) is set with the plain glyph advances,
/// in the math font. Spaces around the string must NOT be emitted (`3 "," 5` adds ≈ 1/3 em on both sides).
#[test]
fn decimal_comma_encoding_is_tight() {
    let bare = gaps(&math("3,5"));
    assert!(bare[1] > 1.0, "bare comma unexpectedly tight: {bare:?}");
    let spaced = gaps(&math("3 \",\" 5"));
    assert!(spaced.iter().all(|g| *g > 1.0), "spaced string comma: {spaced:?}");

    assert_tight("3\",\"5", 0, 2);
    assert_tight("-0\",\"25", 0, 4);
    assert_tight("x = 3\",\"5 dot 2", 2, 4);
    // P(2,5; −1): tight decimal comma, but the semicolon keeps its punctuation space.
    let p = math("P(2\",\"5; -1)");
    let pg = gaps(&p);
    assert!(pg[2].abs() < 0.01 && pg[3].abs() < 0.01, "{pg:?}");
    assert!(pg[5] > 1.0, "semicolon lost its space: {pg:?}");
}

/// `arrow(A B)` (not `vec(...)`, which is a column vector) draws one stretched arrow over both letters.
#[test]
fn vector_arrow_spans_both_letters() {
    let g = math("arrow(A B)");
    let a = g.iter().find(|g| g.ch == "𝐴").expect("A");
    let b = g.iter().find(|g| g.ch == "𝐵").expect("B");
    let arrow: Vec<&PlacedGlyph> = g.iter().filter(|g| g.ch == "\u{20D7}").collect();
    assert!(!arrow.is_empty(), "no arrow glyphs: {g:?}");
    let left = arrow.iter().map(|g| g.x).fold(f64::MAX, f64::min);
    let right = arrow.iter().map(|g| g.x + g.advance).fold(f64::MIN, f64::max);
    assert!(left <= a.x + 0.5, "arrow starts at {left}, A at {}", a.x);
    assert!(
        right >= b.x + b.advance - 0.5,
        "arrow ends at {right}, B ends at {}",
        b.x + b.advance
    );
    // A single-letter vector keeps a single accent.
    let v = math("arrow(v)");
    assert_eq!(v.iter().filter(|g| g.ch == "\u{20D7}").count(), 1, "{v:?}");
}

/// `op("tg")` / `op("ctg")` are upright (plain ASCII glyphs, not math italic) with the same operator space
/// before the argument as the built-in `sin`.
#[test]
fn tg_ctg_upright_with_operator_spacing() {
    let sin_gap = *gaps(&math("sin x")).last().expect("gap");
    for (src, letters) in [("op(\"tg\") x", "tg"), ("op(\"ctg\") x", "ctg")] {
        let g = math(src);
        let word: String = g.iter().take(letters.len()).map(|g| g.ch.as_str()).collect();
        assert_eq!(word, letters, "{src} not upright: {g:?}");
        let gap = *gaps(&g).last().expect("gap");
        assert!(
            (gap - sin_gap).abs() < 0.01 && gap > 1.0,
            "{src}: {gap} vs sin {sin_gap}"
        );
    }
}

/// Spaced units: the space must live inside the string (`10" cm"`); `5 "m"^2` silently loses it.
#[test]
fn unit_space_inside_string() {
    let g = gaps(&math("10\" cm\""));
    assert!(g.iter().all(|x| x.abs() < 0.01), "{g:?}");
    let glyphs = math("10\" cm\"");
    assert_eq!(glyphs[2].ch, " ", "{glyphs:?}");
    let lost = gaps(&math("5 \"m\"^2"));
    assert!(lost[0].abs() < 0.01, "expected the known space loss: {lost:?}");
}

/// Semicolons: fine in a bare sequence, but inside a math *function call* they separate array rows, so an
/// interval written with `lr(...)` must escape it (`\;`). Open intervals are emitted as `\]a; b\[`.
#[test]
fn interval_semicolons() {
    let open = math("\\]a; b\\[");
    let s: String = open.iter().map(|g| g.ch.as_str()).collect();
    assert_eq!(s, "]𝑎;𝑏[", "{open:?}");
    let closed: String = math("[1; 4]").iter().map(|g| g.ch.clone()).collect();
    assert_eq!(closed, "[1;4]");
    let escaped: String = math("lr(\\] a\\; b \\[)").iter().map(|g| g.ch.clone()).collect();
    assert_eq!(escaped, "]𝑎;𝑏[");
}
