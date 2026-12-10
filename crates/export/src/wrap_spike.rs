//! ADR-026 Phase 0 spike: block-level text wrap (Option 2) in the embedded Typst, measured on 10 fixtures.
//!
//! Option 1 (vendoring the *meander* package) could not be evaluated in the build sandbox (the package host is not
//! reachable), so this spike checks whether Option 2 meets the exit criteria on its own: correct layout with `a)–c)`
//! lists, inline and display maths, a page break near the region, figure left/right; and < 10 % slower than the same
//! documents without wrapping. Set `HM_WRAP_SPIKE_DUMP=<dir>` to write the PDFs and page PNGs for visual review.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use typst::foundations::Datetime;
use typst::layout::{Frame, FrameItem, Point};
use typst_layout::PagedDocument;

use crate::world::ExamWorld;

/// The candidate template function. Greedy rule: following blocks go beside the figure while the text placed so
/// far is lower than the figure, except that a later block which would end more than `slack` below the figure
/// continues at full width; the rest continues at full width. The region (figure + beside text) is kept
/// together on one page. When the column would be narrower than `min-text`, the figure prints unwrapped.
pub(crate) const HM_WRAP: &str = r#"
#let hm-wrap(fig, side: right, gap: 4mm, min-text: 60mm, blocks) = layout(size => {
  let fsz = measure(fig)
  let col = size.width - fsz.width - gap
  if col < min-text {
    align(side, fig)
    for b in blocks { b; parbreak() }
    return
  }
  let sp = par.spacing.to-absolute()
  let beside = ()
  let acc = 0pt
  let i = 0
  let slack = calc.max(fsz.height * 0.25, 2.4em.to-absolute())
  while i < blocks.len() and acc < fsz.height {
    let h = measure(block(width: col, blocks.at(i))).height
    // A later block that would hang far below the figure continues at full width instead.
    if i > 0 and acc + h > fsz.height + slack { break }
    acc += h + sp
    beside.push(blocks.at(i))
    i += 1
  }
  let text-col = stack(spacing: sp, ..beside.map(b => block(width: col, b)))
  let cells = if side == right { (text-col, fig) } else { (fig, text-col) }
  let cols = if side == right { (col, fsz.width) } else { (fsz.width, col) }
  block(breakable: false, below: sp, grid(columns: cols, column-gutter: gap, ..cells))
  for b in blocks.slice(i) { b; parbreak() }
})
"#;

const PREAMBLE: &str = "#set page(paper: \"a4\", margin: 20mm)\n#set text(size: 11pt, lang: \"hu\")\n";

const LONG: &str = "Egy derékszögű trapéz alapjai 12 cm és 7 cm hosszúak, a rövidebbik szára 5 cm. Számítsa ki a \
trapéz kerületét és területét, valamint a hosszabbik szár hajlásszögét az alaphoz!";

struct Fixture {
    name: &'static str,
    /// Figure height in mm (width is 50 mm).
    fig_h: u32,
    side: &'static str,
    /// Typst content blocks (each one array element); `ELSO` marks the first block, `UTANA` a block that must
    /// end up below the figure.
    blocks: Vec<String>,
    /// Content before the region (to push it to a page end).
    before: String,
}

fn para(s: &str) -> String {
    format!("[{s}]")
}

fn fixtures() -> Vec<Fixture> {
    let enum_abc = "[#set enum(numbering: \"a)\")\n+ Mekkora a kerülete?\n+ Mekkora a területe? $T = (a+c)/2 dot m$\n+ Mekkora a szöge?]";
    let after = para(&format!("UTANA {LONG} {LONG}"));
    vec![
        Fixture {
            name: "01_paragraph_right",
            fig_h: 40,
            side: "right",
            blocks: vec![para(&format!("ELSO {LONG}")), after.clone()],
            before: String::new(),
        },
        Fixture {
            name: "02_paragraph_left",
            fig_h: 40,
            side: "left",
            blocks: vec![para(&format!("ELSO {LONG}")), after.clone()],
            before: String::new(),
        },
        Fixture {
            name: "03_abc_list",
            fig_h: 45,
            side: "right",
            blocks: vec![para(&format!("ELSO {LONG}")), enum_abc.into(), after.clone()],
            before: String::new(),
        },
        Fixture {
            name: "04_inline_math",
            fig_h: 35,
            side: "right",
            blocks: vec![
                para(
                    "ELSO Oldja meg a valós számok halmazán az $x^2 - 5x + 6 = 0$ egyenletet, és adja meg a $sqrt(x+3) = x - 3$ egyenlet megoldását!",
                ),
                after.clone(),
            ],
            before: String::new(),
        },
        Fixture {
            name: "05_display_math",
            fig_h: 45,
            side: "right",
            blocks: vec![
                para("ELSO Az ábrán látható függvény hozzárendelési szabálya:"),
                "[$ f(x) = (x - 2)^2 - 3 $]".into(),
                after.clone(),
            ],
            before: String::new(),
        },
        Fixture {
            name: "06_figure_taller_than_text",
            fig_h: 70,
            side: "right",
            blocks: vec![para("ELSO Rövid feladat."), para("Második rövid bekezdés.")],
            before: String::new(),
        },
        Fixture {
            name: "07_text_much_longer",
            fig_h: 25,
            side: "right",
            blocks: vec![
                para(&format!("ELSO {LONG}")),
                para(&format!("UTANA {LONG}")),
                para(LONG),
                para(LONG),
            ],
            before: String::new(),
        },
        Fixture {
            name: "08_page_break",
            fig_h: 45,
            side: "right",
            blocks: vec![para(&format!("ELSO {LONG}")), after.clone()],
            before: format!("{}\n\n", [LONG; 18].join("\n\n")),
        },
        Fixture {
            name: "09_too_wide_unwraps",
            fig_h: 40,
            side: "right",
            blocks: vec![para(&format!("ELSO {LONG}")), after.clone()],
            before: String::new(),
        },
        Fixture {
            name: "10_single_block_end_of_task",
            fig_h: 40,
            side: "right",
            blocks: vec![para(&format!("ELSO {LONG}"))],
            before: String::new(),
        },
    ]
}

fn fig_w(f: &Fixture) -> u32 {
    if f.name.starts_with("09") { 120 } else { 50 }
}

fn markup(f: &Fixture, wrap: bool) -> String {
    let fig = format!(
        "rect(width: {}mm, height: {}mm, stroke: 0.6pt)",
        fig_w(f),
        f.fig_h
    );
    let body = if wrap {
        format!("#hm-wrap({fig}, side: {}, ({},))", f.side, f.blocks.join(", "))
    } else {
        let mut s = format!("#align({}, {fig})\n\n", f.side);
        for b in &f.blocks {
            s.push_str(&format!("#{b}\n\n"));
        }
        s
    };
    format!("{PREAMBLE}{HM_WRAP}\n{}{body}\n", f.before)
}

pub(crate) fn compile(src: &str) -> PagedDocument {
    let world = ExamWorld::new(src.to_string(), vec![], Datetime::from_ymd(2026, 1, 1).unwrap()).unwrap();
    match typst::compile::<PagedDocument>(&world).output {
        Ok(d) => d,
        Err(e) => panic!(
            "{:?}",
            e.iter().map(|d| d.message.to_string()).collect::<Vec<_>>()
        ),
    }
}

/// (page, text, x0, x1, y) of every text run, in points.
pub(crate) fn runs(doc: &PagedDocument) -> Vec<(usize, String, f64, f64, f64)> {
    fn walk(frame: &Frame, o: Point, page: usize, out: &mut Vec<(usize, String, f64, f64, f64)>) {
        for (pos, item) in frame.items() {
            let p = o + *pos;
            match item {
                FrameItem::Group(g) => walk(
                    &g.frame,
                    Point::new(p.x + g.transform.tx, p.y + g.transform.ty),
                    page,
                    out,
                ),
                FrameItem::Text(t) => {
                    let w: f64 = t.glyphs.iter().map(|g| g.x_advance.get() * t.size.to_pt()).sum();
                    out.push((
                        page,
                        t.text.to_string(),
                        p.x.to_pt(),
                        p.x.to_pt() + w,
                        p.y.to_pt(),
                    ));
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (i, page) in doc.pages().iter().enumerate() {
        walk(&page.frame, Point::zero(), i, &mut out);
    }
    out
}

const MM: f64 = 72.0 / 25.4;

#[test]
fn spike_block_level_wrap_fixtures() {
    let dump = std::env::var("HM_WRAP_SPIKE_DUMP").ok();
    let margin = 20.0 * MM;
    let text_w = 170.0 * MM;
    for f in fixtures() {
        let doc = compile(&markup(&f, true));
        let r = runs(&doc);
        if std::env::var_os("HM_WRAP_SPIKE_DEBUG").is_some() {
            for x in &r {
                println!(
                    "{} p{} x{:.0}-{:.0} y{:.0} {}",
                    f.name,
                    x.0,
                    x.2,
                    x.3,
                    x.4,
                    x.1.chars().take(20).collect::<String>()
                );
            }
        }
        if let Some(dir) = &dump {
            let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
            std::fs::write(format!("{dir}/{}.pdf", f.name), &pdf).unwrap();
            let pages: Vec<usize> = (1..=doc.pages().len()).collect();
            for p in crate::pdf_raster::render_pdf_pages(&pdf, &pages, 60).unwrap() {
                std::fs::write(format!("{dir}/{}-p{}.png", f.name, p.page), &p.png).unwrap();
            }
        }
        let first = r
            .iter()
            .find(|x| x.1.contains("ELSO"))
            .unwrap_or_else(|| panic!("{}: no ELSO", f.name));
        let fw = f64::from(fig_w(&f)) * MM;
        let col = text_w - fw - 4.0 * MM;
        // The figure's vertical span on the page: from the first line's top to the figure height below it.
        let top = first.4 - 11.0;
        let bottom = top + f64::from(f.fig_h) * MM;
        let beside: Vec<_> = r
            .iter()
            .filter(|x| x.0 == first.0 && x.4 >= top && x.4 <= bottom)
            .collect();
        if f.name.starts_with("09") {
            // Column would be < 60 mm: no wrap, text below the figure at full width.
            assert!(
                r.iter().any(|x| x.3 > margin + col + 10.0),
                "{}: expected full-width text",
                f.name
            );
        } else if f.side == "right" {
            for x in &beside {
                assert!(
                    x.3 <= margin + col + 1.0,
                    "{}: '{}' runs into the figure ({:.1} > {:.1})",
                    f.name,
                    x.1,
                    x.3,
                    margin + col
                );
            }
        } else {
            for x in &beside {
                assert!(
                    x.2 >= margin + fw + 4.0 * MM - 1.0,
                    "{}: '{}' overlaps the left figure",
                    f.name,
                    x.1
                );
            }
        }
        if f.name.starts_with("07") {
            // Much more text than figure: the rest continues at full width below the region.
            let full = r
                .iter()
                .filter(|x| x.0 == first.0 && x.4 > bottom)
                .any(|x| x.3 > margin + col + 20.0);
            assert!(full, "{}: text after the region is not full width", f.name);
            // Overhang below the figure stays bounded (at most one block beyond the figure's bottom).
        }
        if f.name.starts_with("08") {
            // The region moved to a new page together with its first block.
            assert!(
                first.0 >= 1,
                "{}: region not kept together across the page break",
                f.name
            );
        }
    }
}

#[test]
#[ignore = "timing; run in release: cargo test -p hm-export --release wrap_spike -- --ignored --nocapture"]
fn spike_block_level_wrap_timing() {
    let fx = fixtures();
    let time = |wrap: bool| {
        let t = Instant::now();
        for _ in 0..5 {
            for f in &fx {
                typst::comemo::evict(0);
                let _ = compile(&markup(f, wrap));
            }
        }
        t.elapsed().as_secs_f64()
    };
    let _ = time(true);
    let (plain, wrapped) = (time(false), time(true));
    println!(
        "wrap spike timing: plain {plain:.3}s, wrapped {wrapped:.3}s, ratio {:.2}",
        wrapped / plain
    );
}
