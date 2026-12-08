//! Visual inspection helper (not a gate): writes the fixture sheets as PDF and PNG pages into `$HM_DUMP_DIR`.
//!
//! ```text
//! HM_DUMP_DIR=target/visual cargo test -p hm-export --test visual_dump -- --ignored --nocapture
//! ```

mod common;

use std::path::PathBuf;

use common::{FixtureAssets, fixture_answer_parts, fixture_erettsegi, fixture_exam, fixture_gyakorlo};
use hm_export::{Variant, export_pdf_with, render_pages};
use hm_store::model::{
    CellStyle, DocType, DocTypeDef, HeaderCell, HeaderCellKind as K, HeaderLayout, HeaderRow, PrintPrefs,
};

fn cell(kind: K, id: &str, f: impl FnOnce(&mut HeaderCell)) -> HeaderCell {
    let mut c = HeaderCell::new(kind, id);
    f(&mut c);
    c
}

/// A custom "Szóbeli / gyakorlati" type: small row above the title, grade + score boxes, fixed text, score table.
fn custom_type() -> DocTypeDef {
    DocTypeDef {
        id: DocType::new("szobeli-ab12"),
        name: "Gyakorlati dolgozat".into(),
        file_code: "GD".into(),
        header: HeaderLayout {
            rows: vec![
                HeaderRow {
                    above_title: true,
                    cells: vec![
                        cell(K::School, "s", |c| c.style = CellStyle::Text),
                        cell(K::Teacher, "t", |c| c.align = hm_store::model::HAlign::Right),
                    ],
                },
                HeaderRow {
                    above_title: false,
                    cells: vec![
                        cell(K::Name, "n", |c| c.width = 6),
                        cell(K::Custom, "k", |c| {
                            c.label = "Neptun-kód:".into();
                            c.width = 3;
                        }),
                        cell(K::Time, "tm", |c| c.text = Some("20 perc".into())),
                    ],
                },
                HeaderRow {
                    above_title: false,
                    cells: vec![cell(K::ScoreTable, "tb", |_| {})],
                },
                HeaderRow {
                    above_title: false,
                    cells: vec![
                        cell(K::Score, "sc", |c| c.width = 5),
                        cell(K::Grade, "g", |c| c.width = 2),
                    ],
                },
            ],
            ..HeaderLayout::default()
        },
        ..DocTypeDef::default()
    }
}

#[test]
#[ignore = "writes files for manual inspection; run with HM_DUMP_DIR set"]
fn dump_fixture_sheets() {
    let Some(dir) = std::env::var_os("HM_DUMP_DIR").map(PathBuf::from) else {
        eprintln!("HM_DUMP_DIR not set, nothing written");
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut prefs = PrintPrefs {
        school_name: "Kossuth Lajos Gimnázium".into(),
        teacher_name: "Kovács Anna".into(),
        ..PrintPrefs::default()
    };
    prefs.doc_types.push(custom_type());
    let mut rop = fixture_exam();
    rop.doc_type = DocType::ROPDOLGOZAT;
    rop.title = "Röpdolgozat – törtek".into();
    let mut gy = fixture_exam();
    gy.doc_type = DocType::new("szobeli-ab12");
    let assets = FixtureAssets::new();
    let sheets = [
        ("exam", fixture_exam()),
        ("gyakorlo", fixture_gyakorlo()),
        ("reszek", fixture_answer_parts(false)),
        ("reszek-2hasab", fixture_answer_parts(true)),
        ("ropdolgozat", rop),
        ("custom", gy),
        ("erettsegi", fixture_erettsegi()),
    ];
    for (name, ws) in sheets {
        for (suffix, variant) in [
            ("a", Variant::student(0)),
            ("b", Variant::student(1)),
            ("a-megoldas", Variant::solutions(0)),
        ] {
            if variant.group >= ws.doc.groups.len() {
                continue;
            }
            let stem = format!("{name}-{suffix}");
            let pdf = export_pdf_with(&ws, variant, &prefs, &assets).unwrap();
            std::fs::write(dir.join(format!("{stem}.pdf")), &pdf.bytes).unwrap();
            let docx = hm_export::export_docx_with(&ws, variant, &prefs, &assets).unwrap();
            std::fs::write(dir.join(format!("{stem}.docx")), &docx.bytes).unwrap();
            let pages = render_pages(&ws, variant, &prefs, &assets, 110).unwrap();
            for (i, png) in pages.pages.iter().enumerate() {
                std::fs::write(dir.join(format!("{stem}-p{}.png", i + 1)), png).unwrap();
            }
            for w in &pdf.warnings {
                eprintln!("{stem}: {:?} {}", w.code, w.detail);
            }
        }
    }
    eprintln!("written to {}", dir.display());
}
