//! Typst → PDF (ADR-008 §1). Fonts and the standard library are global and parsed once ([`warm_up`]); Typst's
//! memoization cache is kept small between exports, so repeated exports of a 2–4 page sheet take milliseconds.

use std::fmt::Write as _;

use hm_store::model::Worksheet;
use typst::World;
use typst::WorldExt;
use typst::diag::SourceDiagnostic;
use typst::foundations::{Datetime, Label, Selector, Smart};
use typst::introspection::Introspector;
use typst::utils::PicoStr;
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::content::{self, Engines};
use crate::typst_markup::{self, Fallbacks, Located};
use crate::world::ExamWorld;
use crate::{
    AssetSource, ExportError, ExportWarning, PageImages, PdfOutput, PrintPrefs, Variant, WarningCode,
};

/// The fixed "today" of the compiler world. The template never prints it; it only keeps `datetime.today()`
/// deterministic.
fn fixed_today() -> Option<Datetime> {
    Datetime::from_ymd(2000, 1, 1)
}

/// Parses the embedded fonts, builds the Typst standard library and compiles a tiny document, so the first real
/// export is as fast as later ones. Safe to call from any thread, any number of times (e.g. at app start-up on a
/// background thread).
pub fn warm_up() {
    let _ = crate::fonts::font_set();
    let mut src = typst_markup::TEMPLATE.to_string();
    src.push_str("\n#show: hm-setup\n#hm-task(1, [1. feladat])[Győző $x^2 + 1/2 = sqrt(3)$]\n");
    if let Some(today) = fixed_today()
        && let Some(world) = ExamWorld::new(src, Vec::new(), today)
    {
        let _ = typst::compile::<PagedDocument>(&world);
    }
}

pub(crate) fn export(
    ws: &Worksheet,
    variant: Variant,
    prefs: &PrintPrefs,
    assets: &dyn AssetSource,
    engines: &Engines,
) -> Result<PdfOutput, ExportError> {
    let (doc, warnings) = compile(ws, variant, prefs, assets, engines)?;
    let options = PdfOptions {
        ident: Smart::Custom(format!("hahn-matek-{}", ws.uuid)),
        timestamp: None,
        ..PdfOptions::default()
    };
    let bytes = typst_pdf::pdf(&doc, &options).map_err(|diags| ExportError::PdfWrite {
        detail: diags
            .iter()
            .map(|d| d.message.to_string())
            .collect::<Vec<_>>()
            .join("; "),
    })?;
    let page_count = u32::try_from(doc.pages().len()).unwrap_or(u32::MAX);
    drop(doc);
    // Keep the memoization cache warm for the next export but bounded in size.
    typst::comemo::evict(20);
    Ok(PdfOutput {
        bytes,
        page_count,
        warnings,
    })
}

/// Lowest / highest resolution [`render_pages`] accepts.
const MIN_DPI: u32 = 36;
const MAX_DPI: u32 = 300;

/// Renders every page to PNG (white background) at `dpi`, clamped to 36–300.
pub(crate) fn render_pages(
    ws: &Worksheet,
    variant: Variant,
    prefs: &PrintPrefs,
    assets: &dyn AssetSource,
    dpi: u32,
    engines: &Engines,
) -> Result<PageImages, ExportError> {
    let dpi = dpi.clamp(MIN_DPI, MAX_DPI);
    let (doc, warnings) = compile(ws, variant, prefs, assets, engines)?;
    let options = typst_render::RenderOptions {
        pixel_per_pt: typst::utils::Scalar::new(f64::from(dpi) / 72.0),
        render_bleed: false,
    };
    let mut pages = Vec::with_capacity(doc.pages().len());
    for page in doc.pages() {
        let pixmap = typst_render::render(page, &options);
        let png = pixmap.encode_png().map_err(|e| ExportError::PdfWrite {
            detail: format!("png encoding failed: {e}"),
        })?;
        pages.push(png);
    }
    drop(doc);
    typst::comemo::evict(20);
    Ok(PageImages { pages, dpi, warnings })
}

/// Typesets the sheet, retrying with per-element fallbacks for formulas/figures that do not compile.
fn compile(
    ws: &Worksheet,
    variant: Variant,
    prefs: &PrintPrefs,
    assets: &dyn AssetSource,
    engines: &Engines,
) -> Result<(PagedDocument, Vec<ExportWarning>), ExportError> {
    let mut warnings = Vec::new();
    let sheet = content::prepare(ws, variant, prefs, assets, engines, &mut warnings)?;
    let today = fixed_today().ok_or_else(|| ExportError::Typeset {
        detail: "invalid fixed date".into(),
    })?;

    let mut fallbacks = Fallbacks::default();
    // Each retry turns at least one more formula/figure into its fallback; bounded by the element count.
    let mut attempts = 0usize;
    loop {
        attempts += 1;
        let markup = typst_markup::build(&sheet, engines, &fallbacks);
        if attempts == 1 {
            for (_, task, latex) in &markup.precheck_failures {
                warnings.push(ExportWarning {
                    code: WarningCode::MathFallback,
                    task: Some(*task),
                    detail: format!("Typst syntax error in formula {latex:?}"),
                });
            }
        }
        let max_attempts = markup.formulas.len() + markup.figures.len() + 2;
        let world =
            ExamWorld::new(markup.source, markup.files, today).ok_or_else(|| ExportError::Typeset {
                detail: "invalid virtual path".into(),
            })?;
        let result = typst::compile::<PagedDocument>(&world);
        match result.output {
            Ok(doc) => {
                record_tall_tasks(&doc, &mut warnings);
                return Ok((doc, warnings));
            }
            Err(diags) => {
                let mut progressed = false;
                for d in diags.iter() {
                    let ranges = std::iter::once(d.span)
                        .chain(d.trace.iter().map(|t| t.span.into()))
                        .filter(|s| s.id() == Some(world.main()))
                        .filter_map(|s| world.range(s));
                    for r in ranges {
                        if let Some(i) = containing(&markup.formulas, &r) {
                            if fallbacks.formulas.insert(i) {
                                progressed = true;
                                warnings.push(warning(
                                    WarningCode::MathFallback,
                                    &markup.formulas[i],
                                    &d.message,
                                ));
                            }
                        } else if let Some(i) = containing(&markup.figures, &r)
                            && fallbacks.figures.insert(i)
                        {
                            progressed = true;
                            warnings.push(warning(
                                WarningCode::FigureUnavailable,
                                &markup.figures[i],
                                &d.message,
                            ));
                        }
                    }
                }
                if !progressed || attempts >= max_attempts {
                    let detail = describe(&world, &diags);
                    typst::comemo::evict(20);
                    return Err(ExportError::Typeset { detail });
                }
            }
        }
    }
}

fn containing(list: &[Located], r: &std::ops::Range<usize>) -> Option<usize> {
    list.iter()
        .position(|l| l.range.start <= r.start && r.end <= l.range.end)
}

fn warning(code: WarningCode, at: &Located, message: &str) -> ExportWarning {
    ExportWarning {
        code,
        task: Some(at.task),
        detail: format!("{message} (in {:?})", at.what),
    }
}

/// Tasks the template had to make breakable (marked with `<hm-tall>` metadata).
fn record_tall_tasks(doc: &PagedDocument, warnings: &mut Vec<ExportWarning>) {
    let Some(label) = Label::new(PicoStr::intern("hm-tall")) else {
        return;
    };
    for elem in doc.introspector().query(&Selector::Label(label)).iter() {
        let task = elem
            .get_by_name("value")
            .ok()
            .and_then(|v| v.cast::<i64>().ok())
            .and_then(|n| u32::try_from(n).ok());
        warnings.push(ExportWarning {
            code: WarningCode::TaskTooTall,
            task,
            detail: "task taller than a page; allowed to break".into(),
        });
    }
}

/// Developer-facing description of compiler diagnostics (never shown to the teacher).
fn describe(world: &ExamWorld, diags: &[SourceDiagnostic]) -> String {
    let mut s = String::new();
    for d in diags {
        let loc = world
            .range(d.span)
            .and_then(|r| {
                let src = world.main_source();
                let line = src.lines().byte_to_line(r.start)?;
                let snippet: String = src.text().get(r.clone())?.chars().take(80).collect();
                Some(format!("line {}: {snippet:?}", line + 1))
            })
            .unwrap_or_default();
        let _ = writeln!(s, "{:?}: {} {loc}", d.severity, d.message);
    }
    s
}
