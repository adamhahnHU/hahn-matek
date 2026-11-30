//! Visual inspection helper (not a gate): writes the fixture sheets as PDF and PNG pages into `$HM_DUMP_DIR`.
//!
//! ```text
//! HM_DUMP_DIR=target/visual cargo test -p hm-export --test visual_dump -- --ignored --nocapture
//! ```

mod common;

use std::path::PathBuf;

use common::{FixtureAssets, fixture_answer_parts, fixture_exam, fixture_gyakorlo};
use hm_export::{Variant, export_pdf_with, render_pages};
use hm_store::model::PrintPrefs;

#[test]
#[ignore = "writes files for manual inspection; run with HM_DUMP_DIR set"]
fn dump_fixture_sheets() {
    let Some(dir) = std::env::var_os("HM_DUMP_DIR").map(PathBuf::from) else {
        eprintln!("HM_DUMP_DIR not set, nothing written");
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let prefs = PrintPrefs::default();
    let assets = FixtureAssets::new();
    let sheets = [
        ("exam", fixture_exam()),
        ("gyakorlo", fixture_gyakorlo()),
        ("reszek", fixture_answer_parts(false)),
        ("reszek-2hasab", fixture_answer_parts(true)),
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
