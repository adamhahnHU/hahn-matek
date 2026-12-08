//! `import-erettsegi <feladatlap.pdf> [<utmutato.pdf>] --out <file.hahnpack.zip>` (ADR-020): reads an official
//! Érettségi paper (and its javítási-értékelési útmutató) with the vision model and writes a Problem Pack that
//! `import-pack` loads. Keys come from `HM_GEMINI_KEY` / `HM_DEEPSEEK_KEY`.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, bail};
use hm_ai::settings::{AiSettings, TierConfig};
use hm_ai::{MemoryStore, ProviderKind, Router, SecretStore};
use hm_app::erettsegi::{self, ExamImportStep, RawExam};

const USAGE: &str =
    "usage: hahn-matek-cli import-erettsegi <feladatlap.pdf> [<utmutato.pdf>] --out <file.hahnpack.zip>
       [--provider gemini|deepseek] [--model <id>] [--raw <answers.json>] [--from-raw <answers.json>]
       [--draft <draft.json>] [--dump <dir>] [--preview <dir>]";

fn router(provider: &str, model: Option<String>) -> anyhow::Result<Router> {
    let secrets = MemoryStore::new();
    let mut settings = AiSettings {
        allow_fallback: false,
        ..AiSettings::default()
    };
    match provider {
        "gemini" => {
            let key = std::env::var("HM_GEMINI_KEY").context("HM_GEMINI_KEY is not set")?;
            secrets
                .set(ProviderKind::Gemini, &key)
                .map_err(|_| anyhow::anyhow!("key store"))?;
            if let Some(m) = model {
                settings.fast.model = m;
            }
        }
        "deepseek" => {
            let key = std::env::var("HM_DEEPSEEK_KEY").context("HM_DEEPSEEK_KEY is not set")?;
            secrets
                .set(ProviderKind::OpenAiCompatible, &key)
                .map_err(|_| anyhow::anyhow!("key store"))?;
            settings.fast = TierConfig {
                provider: ProviderKind::OpenAiCompatible,
                base_url: "https://api.deepseek.com".into(),
                model: model.unwrap_or_else(|| "deepseek-flash".into()),
                timeout_secs: 300,
            };
        }
        other => bail!("unknown provider {other}\n{USAGE}"),
    }
    Ok(Router::new(settings, Arc::new(secrets)))
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut out: Option<PathBuf> = None;
    let mut provider = "gemini".to_string();
    let mut model: Option<String> = None;
    let mut raw_out: Option<PathBuf> = None;
    let mut from_raw: Option<PathBuf> = None;
    let mut draft_out: Option<PathBuf> = None;
    let mut dump: Option<PathBuf> = None;
    let mut preview: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--provider" => provider = it.next().context(USAGE)?.clone(),
            "--model" => model = Some(it.next().context(USAGE)?.clone()),
            "--raw" => raw_out = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--from-raw" => from_raw = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--draft" => draft_out = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--dump" => dump = Some(PathBuf::from(it.next().context(USAGE)?)),
            "--preview" => preview = Some(PathBuf::from(it.next().context(USAGE)?)),
            other if other.starts_with("--") => bail!("unknown option {other}\n{USAGE}"),
            other => files.push(PathBuf::from(other)),
        }
    }
    if files.is_empty() || files.len() > 2 {
        bail!(USAGE);
    }
    let out = out.context(USAGE)?;
    let fl = Arc::new(std::fs::read(&files[0]).with_context(|| format!("{}", files[0].display()))?);
    let ut = match files.get(1) {
        Some(p) => Some(Arc::new(
            std::fs::read(p).with_context(|| format!("{}", p.display()))?,
        )),
        None => None,
    };
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let started = std::time::Instant::now();
    let progress = |step: ExamImportStep, done: u32, total: u32| {
        eprintln!(
            "[{:>5.1}s] {step:?} {done}/{total}",
            started.elapsed().as_secs_f32()
        );
    };
    let raw: RawExam = match &from_raw {
        Some(p) => {
            // Recorded answers get the same string repair as live ones.
            let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(p)?)?;
            hm_ai::exam_import::repair_strings(&mut v);
            serde_json::from_value(v)?
        }
        None => {
            let router = router(&provider, model)?;
            rt.block_on(erettsegi::read_exam(&router, fl.clone(), ut.clone(), &progress))
                .map_err(|e| anyhow::anyhow!("model call failed: {e:?}"))?
        }
    };
    if let Some(p) = &raw_out {
        std::fs::write(p, serde_json::to_string_pretty(&raw)?)?;
    }
    let draft = rt
        .block_on(erettsegi::build_draft(&raw, fl, ut, &progress))
        .map_err(|e| anyhow::anyhow!("merge failed: {e:?}"))?;
    if let Some(p) = &draft_out {
        std::fs::write(p, serde_json::to_string_pretty(&draft)?)?;
    }
    if let Some(dir) = &dump {
        dump_draft(&draft, dir)?;
    }
    let bytes = erettsegi::write_pack(&draft, "").map_err(|e| anyhow::anyhow!("pack: {e:?}"))?;
    std::fs::write(&out, bytes)?;
    println!(
        "{} task(s), model {}, {} input + {} output tokens, {:.0}s → {}",
        draft.tasks.len(),
        draft.model,
        draft.input_tokens,
        draft.output_tokens,
        started.elapsed().as_secs_f32(),
        out.display()
    );
    for t in &draft.tasks {
        let guide = t.scoring_guide.as_ref().map_or(0, |g| g.parts.len());
        println!(
            "  {:>2}. {:?} {:>2} pont, {} ábra, {} megoldásrész — {}",
            t.number,
            t.exam_part,
            t.points,
            t.figures.len(),
            guide,
            t.checks
                .iter()
                .map(|c| c.message_hu.as_str())
                .collect::<Vec<_>>()
                .join(" | ")
        );
    }
    for w in &draft.warnings_hu {
        println!("  ! {w}");
    }
    if let Some(dir) = &preview {
        render_preview(&out, dir)?;
    }
    Ok(())
}

/// Imports the pack into a fresh bank under `dir` and prints the solution sheet of every task (PDF, PNG pages, docx)
/// exactly as the app would.
fn render_preview(pack: &std::path::Path, dir: &std::path::Path) -> anyhow::Result<()> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir)?;
    let assets = dir.join("assets");
    let mut store = hm_store::Store::open(&dir.join("matek.db"))?;
    let summary = hm_store::pack::import_pack_zip(
        &mut store,
        pack,
        &hm_store::pack::AssetTarget::packs(&assets),
        &mut |_| {},
    )?;
    let page = store.search(&hm_store::model::SearchQuery {
        source_id: Some(summary.source_id.clone()),
        limit: 100,
        ..Default::default()
    })?;
    let mut problems = page
        .items
        .iter()
        .map(|c| store.get_problem(c.id))
        .collect::<Result<Vec<_>, _>>()?;
    problems.sort_by_key(|p| p.exam_number);
    let ws = hm_app::erettsegi::worksheet_from_problems("Érettségi – előnézet", &problems);
    let prefs = hm_store::model::PrintPrefs::default();
    let src = hm_export::DirAssets::new(assets);
    for (name, variant) in [
        ("feladatlap", hm_export::Variant::student(0)),
        ("megoldas", hm_export::Variant::solutions(0)),
    ] {
        let pdf = hm_export::export_pdf_with(&ws, variant, &prefs, &src)?;
        std::fs::write(dir.join(format!("{name}.pdf")), &pdf.bytes)?;
        for w in &pdf.warnings {
            println!("  {name}: {:?} {}", w.code, w.detail);
        }
        let pages = hm_export::render_pages(&ws, variant, &prefs, &src, 80)?;
        for (i, png) in pages.pages.iter().enumerate() {
            std::fs::write(dir.join(format!("{name}-p{:02}.png", i + 1)), png)?;
        }
        let docx = hm_export::export_docx_with(&ws, variant, &prefs, &src)?;
        std::fs::write(dir.join(format!("{name}.docx")), &docx.bytes)?;
    }
    println!("preview → {}", dir.display());
    Ok(())
}

/// Writes every task's statement / guide as Markdown and its figures as PNG files for a visual check.
fn dump_draft(draft: &erettsegi::ExamDraft, dir: &std::path::Path) -> anyhow::Result<()> {
    use base64::Engine as _;
    std::fs::create_dir_all(dir)?;
    for t in &draft.tasks {
        let mut md = format!(
            "# {}. feladat ({:?}, {} pont)\n\n{}\n",
            t.number, t.exam_part, t.points, t.statement_md
        );
        if let Some(g) = &t.scoring_guide {
            md.push_str("\n---\n");
            md.push_str(&serde_json::to_string_pretty(g)?);
        }
        std::fs::write(dir.join(format!("{:02}.md", t.number)), md)?;
        for f in &t.figures {
            let bytes = base64::engine::general_purpose::STANDARD.decode(&f.png_base64)?;
            std::fs::write(dir.join(format!("{:02}-{}.png", t.number, f.id)), bytes)?;
        }
    }
    if let Some(n) = &draft.grading_notes_md {
        std::fs::write(dir.join("notes.md"), n)?;
    }
    Ok(())
}
