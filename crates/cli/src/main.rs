//! `hahn-matek-cli` — headless entry point (ADR-006). Developer/seeding tool; English output is fine here.
//!
//! Commands:
//!   hahn-matek-cli db-info <path/to/matek.db>     open/migrate a database and print counts
//!   hahn-matek-cli import-pack <file.hahnpack.zip> [--db <path>]   (Phase 3)

use std::path::PathBuf;

use anyhow::{Context, bail};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("db-info") => {
            let path = PathBuf::from(args.get(1).context("usage: hahn-matek-cli db-info <db>")?);
            let store = hm_store::Store::open(&path)?;
            let c = store.counts()?;
            println!(
                "schema v{} | problems: {} | sources: {} | inbox pending: {}",
                hm_store::SCHEMA_VERSION,
                c.problems,
                c.sources,
                c.inbox_pending
            );
            Ok(())
        }
        Some("import-pack") => bail!("import-pack arrives in Phase 3 (ADR-006)"),
        _ => {
            eprintln!("usage: hahn-matek-cli <db-info|import-pack> ...");
            std::process::exit(2);
        }
    }
}
