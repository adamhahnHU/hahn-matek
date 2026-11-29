//! `hahn-matek-cli` — headless entry point (ADR-006). Developer/seeding tool; English output is fine here.
//!
//! Commands:
//!   hahn-matek-cli db-info <path/to/matek.db>     open/migrate a database and print counts
//!   hahn-matek-cli import-pack <file.hahnpack.zip> [--db <path>] [--assets <dir>]
//!       imports a Problem Pack (ADR-006); defaults: --db ./matek.db, --assets <db dir>/assets
//!   hahn-matek-cli dev-server [--data-dir <dir>] [--port 1430]
//!       loopback-only HTTP bridge (`POST /call {cmd,args}`) to the app service for browser UI work (ADR-015);
//!       defaults: --data-dir ./target/dev-data, --port 1430

mod dev_server;

use std::path::PathBuf;

use anyhow::{Context, bail};

/// `import-pack <file.hahnpack.zip> [--db <path>] [--assets <dir>]`
fn import_pack(args: &[String]) -> anyhow::Result<()> {
    const USAGE: &str =
        "usage: hahn-matek-cli import-pack <file.hahnpack.zip> [--db <path>] [--assets <dir>]";
    let mut pack: Option<PathBuf> = None;
    let mut db: Option<PathBuf> = None;
    let mut assets: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--db" => db = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--assets" => assets = Some(PathBuf::from(it.next().context(USAGE)?)),
            other if other.starts_with("--") => bail!("unknown option {other}\n{USAGE}"),
            other if pack.is_none() => pack = Some(PathBuf::from(other)),
            _ => bail!(USAGE),
        }
    }
    let pack = pack.context(USAGE)?;
    let db = db.unwrap_or_else(|| PathBuf::from("matek.db"));
    let assets = assets.unwrap_or_else(|| {
        db.parent()
            .map(|p| p.join("assets"))
            .unwrap_or_else(|| PathBuf::from("assets"))
    });
    let mut store = hm_store::Store::open(&db).with_context(|| format!("opening {}", db.display()))?;
    let started = std::time::Instant::now();
    let summary = hm_store::pack::import_pack_zip(
        &mut store,
        &pack,
        &hm_store::pack::AssetTarget::packs(&assets),
        &mut |p| eprintln!("  {}/{} lines", p.done, p.total),
    )
    .map_err(|e| match e {
        hm_store::StoreError::Pack(p) => anyhow::anyhow!("{p} ({})", p.message_hu()),
        other => anyhow::Error::new(other),
    })?;
    println!(
        "source {} | inserted {} | updated {} | duplicates {} | kept local {} | invalid {} | {} ms",
        summary.source_id,
        summary.inserted,
        summary.updated,
        summary.skipped_duplicates.len(),
        summary.kept_local.len(),
        summary.invalid.len(),
        started.elapsed().as_millis()
    );
    for (line, reason) in &summary.invalid {
        println!("  invalid line {line}: {reason}");
    }
    for (line, id) in &summary.kept_local {
        println!("  line {line}: kept local edit of #{id}");
    }
    for (line, msg) in &summary.warnings {
        println!("  warning (line {line}): {msg}");
    }
    println!("{}", summary.summary_hu);
    Ok(())
}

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
        Some("import-pack") => import_pack(&args[1..]),
        Some("dev-server") => dev_server::run(&args[1..]),
        _ => {
            eprintln!("usage: hahn-matek-cli <db-info|import-pack|dev-server> ...");
            std::process::exit(2);
        }
    }
}
