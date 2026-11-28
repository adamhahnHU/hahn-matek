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
    pub size: f64,
}

pub(crate) fn layout(markup: &str) -> PagedDocument {
    let world = ExamWorld::new(markup.to_string(), vec![], Datetime::from_ymd(2026, 1, 1).unwrap()).unwrap();
    let res = typst::compile::<PagedDocument>(&world);
    match res.output {
        Ok(doc) => doc,
        Err(e) => panic!("compile failed: {:?}", e.iter().map(|d| d.message.to_string()).collect::<Vec<_>>()),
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
                        size,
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

#[test]
fn probe_decimal_comma_candidates() {
    let cands = [
        "$3,5$",
        "$3.5$",
        "$3\\,5$",
        "$\"3,5\"$",
        "$3#h(0pt),5$",
        "$class(\"normal\", \",\")$",
        "$3 class(\"normal\", \",\") 5$",
        "$3class(\"normal\", \",\")5$",
        "$3#text[,]5$",
        "$3\",\"5$",
        "$#\"3,5\"$",
        "$num$",
        "$-0\",\"25$",
        "$P(2\",\"5; -1)$",
        "$3 \",\" 5$",
        "$3 class(\"normal\", \",\")5$",
        "$x = 3\",\"5 dot 2$",
        "$arrow(A B)$",
        "$arrow(v)$",
        "$op(\"tg\") x$",
        "$op(\"ctg\") alpha$",
        "$tg x$",
        "$sin x$",
        "$30 degree$",
        "$10 \" cm\"$",
    ];
    for c in cands {
        let src = format!("{PRE}{}", c.replace("$num$", "$#[3,5]$"));
        let g = glyphs(&src);
        let desc: Vec<String> = g.iter().map(|g| format!("{}[{}@{:.2}+{:.2}]", g.ch, &g.family[..6.min(g.family.len())], g.x, g.advance)).collect();
        let gp: Vec<String> = gaps(&g).iter().map(|x| format!("{x:.3}")).collect();
        println!("{c:40} glyphs={} gaps={}", desc.join(" "), gp.join(","));
    }
}
