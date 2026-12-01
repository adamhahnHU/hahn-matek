//! `hahn-matek-cli` — headless entry point (ADR-006). Developer/seeding tool; English output is fine here.
//!
//! Commands:
//!   hahn-matek-cli db-info <path/to/matek.db>     open/migrate a database and print counts
//!   hahn-matek-cli import-pack <file.hahnpack.zip> [--db <path>] [--assets <dir>]
//!                  [--on-duplicate skip|update|keep-both] [--dry-run]
//!       imports a Problem Pack (ADR-006); defaults: --db ./matek.db, --assets <db dir>/assets, skip
//!   hahn-matek-cli import-word <file.docx|file.doc> [--assets <dir>] [--json]
//!       splits a legacy Word worksheet into staged problems (ADR-012) and prints them; nothing is saved
//!   hahn-matek-cli import-erettsegi <feladatlap.pdf> [<utmutato.pdf>] --out <file.hahnpack.zip>
//!                  [--provider gemini|deepseek] [--model <id>] [--raw <answers.json>] [--from-raw <answers.json>]
//!                  [--draft <draft.json>] [--dump <dir>]
//!       reads an official Érettségi paper + scoring guide with the vision model into a Problem Pack (ADR-020);
//!       keys from HM_GEMINI_KEY / HM_DEEPSEEK_KEY
//!   hahn-matek-cli dev-server [--data-dir <dir>] [--port 1430]
//!       loopback-only HTTP bridge (`POST /call {cmd,args}`) to the app service for browser UI work (ADR-015);
//!       defaults: --data-dir ./target/dev-data, --port 1430

mod dev_server;
mod erettsegi;

use std::path::PathBuf;

use anyhow::{Context, bail};
use hm_store::pack::{DuplicatePolicy, ImportOptions};

/// `import-pack <file.hahnpack.zip> [--db <path>] [--assets <dir>] [--on-duplicate skip|update|keep-both] [--dry-run]`
fn import_pack(args: &[String]) -> anyhow::Result<()> {
    const USAGE: &str = "usage: hahn-matek-cli import-pack <file.hahnpack.zip> [--db <path>] [--assets <dir>] \
                         [--on-duplicate skip|update|keep-both] [--dry-run]";
    let mut pack: Option<PathBuf> = None;
    let mut db: Option<PathBuf> = None;
    let mut assets: Option<PathBuf> = None;
    let mut on_duplicate = DuplicatePolicy::Skip;
    let mut dry_run = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--db" => db = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--assets" => assets = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--dry-run" => dry_run = true,
            "--on-duplicate" => {
                on_duplicate = match it.next().context(USAGE)?.as_str() {
                    "skip" => DuplicatePolicy::Skip,
                    "update" => DuplicatePolicy::Update,
                    "keep-both" => DuplicatePolicy::KeepBoth,
                    other => bail!("unknown duplicate policy {other}\n{USAGE}"),
                }
            }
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
    let summary = hm_store::pack::import_pack_zip_with(
        &mut store,
        &pack,
        &hm_store::pack::AssetTarget::packs(&assets),
        ImportOptions {
            on_duplicate,
            dry_run,
        },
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
    if dry_run {
        println!("(dry run: nothing was written)");
    }
    Ok(())
}

/// `import-word <file.docx|file.doc> [--assets <dir>] [--json]` — prints the staged problems (nothing is saved to
/// a database; images are copied to `<assets>/import/`).
fn import_word(args: &[String]) -> anyhow::Result<()> {
    const USAGE: &str = "usage: hahn-matek-cli import-word <file.docx|file.doc> [--assets <dir>] [--json]";
    let mut file: Option<PathBuf> = None;
    let mut assets: Option<PathBuf> = None;
    let mut json = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--assets" => assets = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--json" => json = true,
            other if other.starts_with("--") => bail!("unknown option {other}\n{USAGE}"),
            other if file.is_none() => file = Some(PathBuf::from(other)),
            _ => bail!(USAGE),
        }
    }
    let file = file.context(USAGE)?;
    let assets = assets.unwrap_or_else(|| PathBuf::from("assets"));
    let result = hm_export::docx_import::import_word_file(&file, &assets)
        .map_err(|e| anyhow::anyhow!("{e} ({})", file.display()))?;
    if json {
        let problems: Vec<serde_json::Value> = result
            .problems
            .iter()
            .map(|p| {
                serde_json::json!({
                    "label": p.label,
                    "content_doc": p.content_doc,
                    "solution_doc": p.solution_doc,
                    "diagrams": p.diagrams,
                    "points": p.points,
                    "warnings_hu": p.warnings_hu,
                })
            })
            .collect();
        let out = serde_json::json!({ "problems": problems, "warnings_hu": result.warnings_hu });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    println!("{} problem(s) found in {}", result.problems.len(), file.display());
    for p in &result.problems {
        let text = hm_math_core::doc::plain_text(&p.content_doc).replace('\n', " / ");
        let preview: String = text.chars().take(100).collect();
        let points = p.points.map(|n| format!(" [{n} pont]")).unwrap_or_default();
        println!("  {}{points} {preview}", p.label);
        if !p.diagrams.is_empty() {
            println!("      figures: {}", p.diagrams.len());
        }
        if p.solution_doc.is_some() {
            println!("      has solution");
        }
        for w in &p.warnings_hu {
            println!("      warning: {w}");
        }
    }
    for w in &result.warnings_hu {
        println!("warning: {w}");
    }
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
        Some("import-word") => import_word(&args[1..]),
        Some("dev-server") => dev_server::run(&args[1..]),
        Some("import-erettsegi") => erettsegi::run(&args[1..]),
        _ => {
            eprintln!(
                "usage: hahn-matek-cli <db-info|import-pack|import-word|import-erettsegi|dev-server> ..."
            );
            std::process::exit(2);
        }
    }
}
