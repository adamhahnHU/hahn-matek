//! Print preview and print preferences (2026-11-30, ADR-008 §5, ADR-015). Command handlers for: `render_pages`,
//! `get_print_prefs`, `save_print_prefs`.
//!
//! * `render_pages` typesets the exact document the PDF export produces and returns one PNG per A4 page as `data:`
//!   URLs. The UI shows them as the preview and prints *these images* (not the app window), so the preview never
//!   depends on a PDF viewer inside the webview.
//! * Print preferences are the teacher's "set once, keep forever" settings, stored as JSON in `settings` under
//!   [`PRINT_PREFS_KEY`]; every export reads them ([`load_print_prefs`]).

use std::time::Instant;

use base64::Engine as _;
use hm_store::Store;
use hm_store::model::{HeaderField, PrintPrefs};
use serde::Deserialize;
use serde_json::Value;

use crate::contracts::PagePreview;
use crate::service::{export_variant, join_error, parse, to_json};
use crate::{AppService, CommandError, EventSink, ExportRequest};

/// Store `settings` key of the print preferences (JSON of [`PrintPrefs`]).
pub const PRINT_PREFS_KEY: &str = "print.prefs";

/// Preview resolution when the UI does not ask for one.
pub const DEFAULT_PREVIEW_DPI: u32 = 150;
/// Highest resolution `render_pages` produces (printing).
pub const MAX_PREVIEW_DPI: u32 = 300;
const MIN_PREVIEW_DPI: u32 = 36;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderArgs {
    request: ExportRequest,
    #[serde(default)]
    dpi: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrefsArgs {
    prefs: PrintPrefs,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

/// Returns `None` when `cmd` is not one of this module's commands.
pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    match cmd {
        "render_pages" => Some(render_pages(svc, args.clone()).await),
        "get_print_prefs" => Some(get_print_prefs(svc, args.clone())),
        "save_print_prefs" => Some(save_print_prefs(svc, args.clone())),
        _ => None,
    }
}

/// The saved print preferences, or the defaults when none are saved (or the stored value is unreadable).
pub(crate) fn load_print_prefs(store: &Store) -> PrintPrefs {
    store
        .get_setting(PRINT_PREFS_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .map(normalize)
        .unwrap_or_default()
}

/// Clamps / tidies preferences before saving: font size 10–13 pt, trimmed names, no duplicate header fields.
fn normalize(mut p: PrintPrefs) -> PrintPrefs {
    p.font_size_pt = p.font_size_pt.clamp(10, 13);
    p.school_name = p.school_name.trim().to_string();
    p.teacher_name = p.teacher_name.trim().to_string();
    p.time_minutes = p.time_minutes.min(600);
    for d in [&mut p.temazaro, &mut p.gyakorlo] {
        let mut seen: Vec<HeaderField> = Vec::with_capacity(d.header_fields.len());
        d.header_fields.retain(|f| {
            if seen.contains(f) {
                false
            } else {
                seen.push(*f);
                true
            }
        });
    }
    p
}

fn get_print_prefs(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    parse::<NoArgs>(args)?;
    to_json(load_print_prefs(&*svc.store()?))
}

fn save_print_prefs(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: PrefsArgs = parse(args)?;
    let prefs = normalize(a.prefs);
    let json = serde_json::to_string(&prefs).map_err(|_| CommandError::Storage)?;
    svc.store()?.set_setting(PRINT_PREFS_KEY, &json)?;
    to_json(prefs)
}

async fn render_pages(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a: RenderArgs = parse(args)?;
    let dpi = a
        .dpi
        .unwrap_or(DEFAULT_PREVIEW_DPI)
        .clamp(MIN_PREVIEW_DPI, MAX_PREVIEW_DPI);
    let prefs = load_print_prefs(&*svc.store()?);
    let assets_dir = svc.assets_dir.clone();
    let preview = tokio::task::spawn_blocking(move || -> Result<PagePreview, CommandError> {
        let started = Instant::now();
        let ws = &a.request.worksheet;
        let variant = export_variant(a.request.variant);
        let assets = hm_export::DirAssets::new(assets_dir);
        let out = hm_export::render_pages(ws, variant, &prefs, &assets, dpi)?;
        let pages = out
            .pages
            .iter()
            .map(|png| {
                format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(png)
                )
            })
            .collect();
        Ok(PagePreview {
            pages,
            dpi: out.dpi,
            file_name: hm_export::suggested_file_name(ws, variant, "pdf"),
            elapsed_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
        })
    })
    .await
    .map_err(join_error)??;
    to_json(preview)
}
