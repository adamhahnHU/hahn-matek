//! Érettségi PDF import (ADR-020): feladatlap (+ optional útmutató) PDFs → reviewed draft → Problem Pack.
//!
//! Pipeline: rasterize (hm-export) → index each document (one vision call over all pages at low resolution) →
//! task-batched extraction calls (≤ [`MAX_BATCH_PAGES`] pages, up to [`PARALLEL_CALLS`] at a time) → deterministic
//! merge: figure crops, Hungarian notation via `hm-math-core`, points cross-checks → [`ExamDraft`] for the review
//! screen. Saving writes a `*.hahnpack.zip` and loads it through the regular pack importer, the same path the CLI's
//! `import-erettsegi` uses for bulk seeding.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write as _;
use std::sync::Arc;

use base64::Engine as _;
use hm_ai::exam_import::{
    self, Called, ExamDoc, ExamIndex, PageImage, RawFigure, RawGuideTask, RawTask, box_to_fractions,
};
use hm_ai::{AiError, Router, Usage};
use hm_store::exam_ref;
use hm_store::model::{
    ExamLevel, ExamPart, ExamSession, ExamVariant, GuidePart, GuideRow, GuideSolution, ScoringGuide,
    TemakorFo,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use crate::CommandError;

/// Pages per extraction call (a task spanning more pages travels alone with all of them).
pub const MAX_BATCH_PAGES: usize = 6;
/// Concurrent extraction calls.
pub const PARALLEL_CALLS: usize = 3;
/// Resolution of the index call (all pages), of the extraction calls and of figure crops.
pub const INDEX_DPI: u32 = 60;
pub const READ_DPI: u32 = 150;
pub const CROP_DPI: u32 = 220;

// ------------------------------------------------------------------ IPC contract

/// Exam metadata detected on the cover (editable on the review screen).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExamMeta {
    pub exam_year: u16,
    pub exam_session: ExamSession,
    pub exam_level: ExamLevel,
    /// Which paper of the session (ADR-024 §1); absent = the main paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_variant: Option<ExamVariant>,
    /// ISO day, needed to tell same-session main papers apart (2005 May).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_date: Option<String>,
    /// Sample paper number, or the order of same-session main papers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub exam_variant_no: Option<u8>,
}

/// A cropped figure of the draft (PNG, base64 for the preview and the pack).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftFigure {
    /// `fig1` … for the statement, `ut-…` for figures of the official solution.
    pub id: String,
    pub png_base64: String,
    pub width_px: u32,
    pub height_px: u32,
    pub alt_hu: String,
    /// Print width (mm) derived from the original size on the page.
    pub width_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftPartPoints {
    pub label: String,
    pub points: u32,
}

/// A deterministic check of one task (green when `ok`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftCheck {
    pub ok: bool,
    pub message_hu: String,
}

/// One task on the review screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DraftTask {
    pub number: u32,
    pub exam_part: ExamPart,
    /// Normalized Markdown-math statement (figures as `![…](asset:<id>)`).
    pub statement_md: String,
    /// The same as a document (preview).
    pub content_doc: Value,
    /// Official maximum points.
    pub points: u32,
    pub part_points: Vec<DraftPartPoints>,
    /// Texts of the framed answer boxes (`B =`), shown as a hint.
    pub answer_labels: Vec<String>,
    pub figures: Vec<DraftFigure>,
    pub scoring_guide: Option<ScoringGuide>,
    pub temakor_fo: TemakorFo,
    pub temakor_al: Option<String>,
    pub evfolyam: u8,
    pub nehezseg: u8,
    pub checks: Vec<DraftCheck>,
    /// Set by the teacher: not saved.
    pub skip: bool,
}

/// The whole reviewed exam.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExamDraft {
    pub meta: ExamMeta,
    /// The útmutató's general rules ("Fontos tudnivalók"), stored once on the exam source.
    pub grading_notes_md: Option<String>,
    pub has_guide: bool,
    pub tasks: Vec<DraftTask>,
    /// Exam-level notes (e.g. a task found in only one of the documents).
    pub warnings_hu: Vec<String>,
    /// Model that read the pages (informational).
    pub model: String,
    #[ts(type = "number")]
    pub input_tokens: u64,
    #[ts(type = "number")]
    pub output_tokens: u64,
}

/// Progress of `erettsegi_analyze` (event [`ERETTSEGI_PROGRESS_EVENT`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ExamImportProgress {
    pub step: ExamImportStep,
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExamImportStep {
    /// Rendering the PDF pages.
    Pages,
    /// Recognizing page kinds and task positions.
    Index,
    /// Reading the tasks / official solutions.
    Read,
    /// Cropping figures and checking points.
    Check,
}

pub const ERETTSEGI_PROGRESS_EVENT: &str = "erettsegi_progress";

// ------------------------------------------------------------------ errors

fn ai(e: AiError) -> CommandError {
    CommandError::from(e)
}

fn raster(_: hm_export::pdf_raster::RasterError) -> CommandError {
    CommandError::PdfUnreadable
}

// ------------------------------------------------------------------ pipeline

/// Rendering is CPU work: off the async runtime.
async fn render(pdf: Arc<Vec<u8>>, pages: Vec<usize>, dpi: u32) -> Result<Vec<PageImage>, CommandError> {
    tokio::task::spawn_blocking(move || hm_export::pdf_raster::render_pdf_pages(&pdf, &pages, dpi))
        .await
        .map_err(crate::service::join_error)?
        .map_err(raster)
        .map(|v| {
            v.into_iter()
                .map(|p| PageImage {
                    page: u32::try_from(p.page).unwrap_or(0),
                    png: p.png,
                })
                .collect()
        })
}

struct Totals {
    model: String,
    usage: Usage,
}

impl Totals {
    fn add<T>(&mut self, c: &Called<T>) {
        self.usage.input_tokens += c.usage.input_tokens;
        self.usage.output_tokens += c.usage.output_tokens;
        if self.model.is_empty() {
            self.model = c.model.clone();
        }
    }
}

/// Groups tasks (in number order) into batches whose page union stays within [`MAX_BATCH_PAGES`].
pub fn batches(index: &ExamIndex, skip_pages: &BTreeSet<u32>) -> Vec<(Vec<u32>, Vec<u32>)> {
    let mut tasks: Vec<(u32, BTreeSet<u32>)> = index
        .tasks
        .iter()
        .map(|t| {
            (
                t.number,
                t.pages
                    .iter()
                    .copied()
                    .filter(|p| !skip_pages.contains(p))
                    .collect(),
            )
        })
        .filter(|(_, p): &(u32, BTreeSet<u32>)| !p.is_empty())
        .collect();
    tasks.sort_by_key(|(n, _)| *n);
    tasks.dedup_by_key(|(n, _)| *n);
    let mut out: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
    let mut cur: (Vec<u32>, BTreeSet<u32>) = (Vec::new(), BTreeSet::new());
    for (n, pages) in tasks {
        let union: BTreeSet<u32> = cur.1.union(&pages).copied().collect();
        if !cur.0.is_empty() && union.len() > MAX_BATCH_PAGES {
            out.push((
                std::mem::take(&mut cur.0),
                std::mem::take(&mut cur.1).into_iter().collect(),
            ));
            cur = (vec![n], pages);
        } else {
            cur.0.push(n);
            cur.1 = union;
        }
    }
    if !cur.0.is_empty() {
        out.push((cur.0, cur.1.into_iter().collect()));
    }
    out
}

fn subtopic_list() -> String {
    TemakorFo::ALL
        .iter()
        .map(|b| format!("{}: {}", b.code(), hm_store::nat_subtopics(*b).join("; ")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// What the model read, before the deterministic merge (also the recorded fixture of the regression test).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RawExam {
    pub fl_index: ExamIndex,
    pub ut_index: Option<ExamIndex>,
    pub tasks: Vec<RawTask>,
    pub guides: Vec<RawGuideTask>,
    pub notes_md: Option<String>,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Reads both documents with the model. `progress(step, done, total)`.
pub async fn read_exam(
    router: &Router,
    feladatlap: Arc<Vec<u8>>,
    utmutato: Option<Arc<Vec<u8>>>,
    progress: &(dyn Fn(ExamImportStep, u32, u32) + Sync),
) -> Result<RawExam, CommandError> {
    let router = exam_import::exam_router(router);
    let mut totals = Totals {
        model: String::new(),
        usage: Usage::default(),
    };

    // 1. Pages.
    progress(ExamImportStep::Pages, 0, 1);
    let fl_count = hm_export::pdf_raster::pdf_page_count(&feladatlap).map_err(raster)?;
    let ut_count = match &utmutato {
        Some(u) => Some(hm_export::pdf_raster::pdf_page_count(u).map_err(raster)?),
        None => None,
    };
    if fl_count == 0 || fl_count > 80 || ut_count.is_some_and(|c| c == 0 || c > 80) {
        return Err(CommandError::PdfUnreadable);
    }
    let fl_small = render(feladatlap.clone(), (1..=fl_count).collect(), INDEX_DPI).await?;
    let ut_small = match (&utmutato, ut_count) {
        (Some(u), Some(c)) => Some(render(u.clone(), (1..=c).collect(), INDEX_DPI).await?),
        _ => None,
    };
    progress(ExamImportStep::Pages, 1, 1);

    // 2. Index both documents in parallel.
    progress(ExamImportStep::Index, 0, 1);
    let fl_index_fut = exam_import::index_document(&router, ExamDoc::Feladatlap, &fl_small);
    let (fl_index, ut_index) = match &ut_small {
        Some(pages) => {
            let ut_fut = exam_import::index_document(&router, ExamDoc::Utmutato, pages);
            let (a, b) = tokio::join!(fl_index_fut, ut_fut);
            (a.map_err(ai)?, Some(b.map_err(ai)?))
        }
        None => (fl_index_fut.await.map_err(ai)?, None),
    };
    totals.add(&fl_index);
    if let Some(u) = &ut_index {
        totals.add(u);
    }
    let fl_index = fl_index.value;
    let ut_index = ut_index.map(|c| c.value);
    progress(ExamImportStep::Index, 1, 1);

    // 3. Extraction batches.
    let non_task = |idx: &ExamIndex| -> BTreeSet<u32> {
        idx.pages
            .iter()
            .filter(|p| !matches!(p.kind.as_str(), "tasks" | "other"))
            .map(|p| p.page)
            .collect()
    };
    let fl_batches = batches(&fl_index, &non_task(&fl_index));
    let ut_batches = ut_index
        .as_ref()
        .map(|i| batches(i, &non_task(i)))
        .unwrap_or_default();
    let notes_pages: Vec<usize> = ut_index
        .as_ref()
        .map(|i| {
            i.pages
                .iter()
                .filter(|p| p.kind == "rules")
                .filter_map(|p| usize::try_from(p.page).ok())
                .collect()
        })
        .unwrap_or_default();
    let total = u32::try_from(fl_batches.len() + ut_batches.len() + usize::from(!notes_pages.is_empty()))
        .unwrap_or(u32::MAX);
    progress(ExamImportStep::Read, 0, total);

    enum Job {
        Tasks(Vec<u32>, Vec<PageImage>),
        Guide(Vec<u32>, Vec<PageImage>),
        Notes(Vec<PageImage>),
    }
    enum Out {
        Tasks(Called<Vec<RawTask>>),
        Guide(Called<Vec<RawGuideTask>>),
        Notes(Called<String>),
    }
    let mut jobs = Vec::new();
    for (numbers, pages) in fl_batches {
        let pages = pages
            .into_iter()
            .filter_map(|p| usize::try_from(p).ok())
            .collect();
        jobs.push(Job::Tasks(
            numbers,
            render(feladatlap.clone(), pages, READ_DPI).await?,
        ));
    }
    if let Some(u) = &utmutato {
        for (numbers, pages) in ut_batches {
            let pages = pages
                .into_iter()
                .filter_map(|p| usize::try_from(p).ok())
                .collect();
            jobs.push(Job::Guide(numbers, render(u.clone(), pages, READ_DPI).await?));
        }
        if !notes_pages.is_empty() {
            jobs.push(Job::Notes(render(u.clone(), notes_pages, READ_DPI).await?));
        }
    }
    let subtopics = Arc::new(subtopic_list());
    let sem = Arc::new(tokio::sync::Semaphore::new(PARALLEL_CALLS));
    let mut set = tokio::task::JoinSet::new();
    for job in jobs {
        let router = router.clone();
        let sem = sem.clone();
        let subtopics = subtopics.clone();
        set.spawn(async move {
            let _permit = sem.acquire_owned().await.map_err(|_| AiError::BadResponse)?;
            match job {
                Job::Tasks(n, p) => exam_import::extract_tasks(&router, &p, &n, &subtopics)
                    .await
                    .map(Out::Tasks),
                Job::Guide(n, p) => exam_import::extract_guide(&router, &p, &n).await.map(Out::Guide),
                Job::Notes(p) => exam_import::transcribe_notes(&router, &p).await.map(Out::Notes),
            }
        });
    }
    let mut raw = RawExam {
        fl_index,
        ut_index,
        ..RawExam::default()
    };
    let mut done = 0;
    let mut first_err: Option<CommandError> = None;
    while let Some(joined) = set.join_next().await {
        match joined.map_err(crate::service::join_error) {
            Ok(Ok(out)) => match out {
                Out::Tasks(c) => {
                    totals.add(&c);
                    raw.tasks.extend(c.value);
                }
                Out::Guide(c) => {
                    totals.add(&c);
                    raw.guides.extend(c.value);
                }
                Out::Notes(c) => {
                    totals.add(&c);
                    raw.notes_md = Some(c.value);
                }
            },
            Ok(Err(e)) => {
                first_err.get_or_insert(ai(e));
            }
            Err(e) => {
                first_err.get_or_insert(e);
            }
        }
        done += 1;
        progress(ExamImportStep::Read, done, total);
    }
    if let Some(e) = first_err {
        return Err(e);
    }
    raw.tasks.sort_by_key(|t| t.number);
    raw.guides.sort_by_key(|t| t.number);
    raw.model = totals.model;
    raw.input_tokens = totals.usage.input_tokens;
    raw.output_tokens = totals.usage.output_tokens;
    Ok(raw)
}

// ------------------------------------------------------------------ merge

fn session_of(s: &str) -> Option<ExamSession> {
    match s.trim().to_lowercase().as_str() {
        "majus" | "május" => Some(ExamSession::Majus),
        "oktober" | "október" => Some(ExamSession::Oktober),
        "februar" | "február" => Some(ExamSession::Februar),
        _ => None,
    }
}

fn level_of(s: &str) -> Option<ExamLevel> {
    match s.trim().to_lowercase().as_str() {
        "kozep" | "közép" | "kozepszint" | "középszint" => Some(ExamLevel::Kozep),
        "emelt" => Some(ExamLevel::Emelt),
        _ => None,
    }
}

fn part_of(s: &str, number: u32) -> ExamPart {
    let t = s
        .trim()
        .trim_end_matches('.')
        .replace([' ', '.'], "")
        .to_uppercase();
    match t.as_str() {
        "I" => ExamPart::I,
        "II/A" | "IIA" => ExamPart::IIA,
        "II/B" | "IIB" => ExamPart::IIB,
        "II" => ExamPart::II,
        // Középszint layout: 1–12 part I, 13–15 II/A, 16–18 II/B.
        _ if number <= 12 => ExamPart::I,
        _ if number <= 15 => ExamPart::IIA,
        _ => ExamPart::IIB,
    }
}

fn branch_of(code: &str) -> TemakorFo {
    TemakorFo::ALL
        .into_iter()
        .find(|b| b.code() == code.trim())
        .unwrap_or(TemakorFo::SzamelmeletAlgebra)
}

fn norm_md(md: &str) -> String {
    // Table rules inside `array` have no meaning for the bank's documents (layout, not notation): drop them before the
    // shared normalizer sees the math.
    let md = md.replace("\\hline", " ");
    hm_math_core::normalize_text(md.trim()).0
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Collapses `a)` / `a` / `(a)` into `a)`.
fn sub_label(s: &str) -> Option<String> {
    let t = s.trim().trim_start_matches('(').trim_end_matches(')').trim();
    (!t.is_empty()).then(|| format!("{t})"))
}

/// Renders pages for crops lazily (cached per document + page).
struct Cropper {
    pdf: Arc<Vec<u8>>,
    pages: HashMap<u32, Vec<u8>>,
}

impl Cropper {
    async fn crop(&mut self, fig: &RawFigure) -> Option<(Vec<u8>, u32, u32)> {
        let bbox = box_to_fractions(&fig.box_2d)?;
        if !self.pages.contains_key(&fig.page) {
            let page = usize::try_from(fig.page).ok()?;
            let png = render(self.pdf.clone(), vec![page], CROP_DPI)
                .await
                .ok()?
                .pop()?
                .png;
            self.pages.insert(fig.page, png);
        }
        let png = self.pages.get(&fig.page)?.clone();
        tokio::task::spawn_blocking(move || hm_export::pdf_raster::crop_png(&png, bbox, 0.012).ok())
            .await
            .ok()
            .flatten()
    }
}

/// Unique, pack-safe figure id.
fn figure_id(prefix: &str, raw: &str, used: &mut BTreeSet<String>) -> String {
    let base: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let base = if base.is_empty() { "abra".into() } else { base };
    let base = format!("{prefix}{base}");
    let mut id = base.clone();
    let mut n = 2;
    while !used.insert(id.clone()) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Replaces `(asset:<from>)` references.
fn rewrite_ref(md: &str, from: &str, to: &str) -> String {
    md.replace(&format!("(asset:{from})"), &format!("(asset:{to})"))
}

/// A `ScoringGuide` from the model's guide task (not yet normalized: the store normalizes on save).
fn guide_of(g: &RawGuideTask) -> ScoringGuide {
    ScoringGuide {
        parts: g
            .parts
            .iter()
            .map(|p| GuidePart {
                label: sub_label(&p.label),
                total_points: p.total_points,
                solutions: p
                    .solutions
                    .iter()
                    .map(|s| GuideSolution {
                        title: non_empty(&s.title),
                        rows: s
                            .rows
                            .iter()
                            .map(|r| GuideRow {
                                content_md: norm_md(&r.content_md),
                                points: (!r.points_text.trim().is_empty() || r.points > 0)
                                    .then_some(r.points),
                                points_text: r.points_text.trim().to_string(),
                                note_md: non_empty(&r.note_md).map(|n| norm_md(&n)),
                                unit_break: r.unit_break,
                            })
                            .collect(),
                        remarks_md: s
                            .remarks_md
                            .iter()
                            .filter_map(|m| non_empty(m))
                            .map(|m| norm_md(&m))
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
        notes_md: g
            .notes_md
            .iter()
            .filter_map(|m| non_empty(m))
            .map(|m| norm_md(&m))
            .collect(),
    }
}

fn label_hu(label: &Option<String>) -> String {
    label
        .as_deref()
        .map_or_else(String::new, |l| format!("{l} rész "))
}

/// Deterministic cross-checks (ADR-020 §5). Never fails: reports amber lines.
pub fn check_task(
    points: u32,
    part_points: &[DraftPartPoints],
    guide: Option<&ScoringGuide>,
    has_ut: bool,
) -> Vec<DraftCheck> {
    let mut out = Vec::new();
    let warn = |m: String| DraftCheck {
        ok: false,
        message_hu: m,
    };
    let Some(g) = guide else {
        if has_ut {
            out.push(warn(
                "Ehhez a feladathoz nem találtuk meg a hivatalos megoldást.".into(),
            ));
        }
        return out;
    };
    let total = g.total_points();
    if points > 0 && total != points {
        out.push(warn(format!(
            "A hivatalos megoldás összpontszáma ({total} pont) eltér a feladatlapon szereplőtől ({points} pont)."
        )));
    }
    for pp in part_points {
        match g
            .parts
            .iter()
            .find(|p| p.label.as_deref() == Some(pp.label.as_str()))
        {
            None => out.push(warn(format!(
                "A(z) {} részhez nem találtunk megoldást.",
                pp.label
            ))),
            Some(p) if p.total_points != pp.points => out.push(warn(format!(
                "A(z) {} rész pontszáma a megoldásban {} pont, a feladatlapon {} pont.",
                pp.label, p.total_points, pp.points
            ))),
            Some(_) => {}
        }
    }
    for p in &g.parts {
        for (i, s) in p.solutions.iter().enumerate() {
            let sum: u32 = s.rows.iter().filter_map(|r| r.points).sum();
            if s.rows.is_empty() {
                out.push(warn(format!(
                    "A(z) {}megoldásából hiányoznak a sorok.",
                    label_hu(&p.label)
                )));
            } else if sum != p.total_points {
                let which = s.title.clone().unwrap_or_else(|| format!("{}. megoldás", i + 1));
                out.push(warn(format!(
                    "A(z) {}{which} sorai {sum} pontot adnak ki, az összesen {} pont.",
                    label_hu(&p.label),
                    p.total_points
                )));
            }
        }
    }
    if out.is_empty() {
        out.push(DraftCheck {
            ok: true,
            message_hu: "A pontszámok egyeznek a hivatalos megoldással.".into(),
        });
    }
    out
}

/// Deterministic merge of what the model read into the review draft (figures cropped from the PDFs).
pub async fn build_draft(
    raw: &RawExam,
    feladatlap: Arc<Vec<u8>>,
    utmutato: Option<Arc<Vec<u8>>>,
    progress: &(dyn Fn(ExamImportStep, u32, u32) + Sync),
) -> Result<ExamDraft, CommandError> {
    let has_ut = utmutato.is_some();
    let meta_src = if raw.fl_index.exam_year > 0 {
        &raw.fl_index
    } else {
        raw.ut_index.as_ref().unwrap_or(&raw.fl_index)
    };
    let meta = ExamMeta {
        exam_year: u16::try_from(meta_src.exam_year)
            .ok()
            .filter(|y| (1990..=2100).contains(y))
            .unwrap_or(2026),
        exam_session: session_of(&meta_src.exam_session).unwrap_or(ExamSession::Majus),
        exam_level: level_of(&meta_src.exam_level).unwrap_or(ExamLevel::Kozep),
        exam_variant: None,
        exam_date: None,
        exam_variant_no: None,
    };
    let mut fl_crop = Cropper {
        pdf: feladatlap,
        pages: HashMap::new(),
    };
    let mut ut_crop = utmutato.map(|pdf| Cropper {
        pdf,
        pages: HashMap::new(),
    });
    let index_parts: HashMap<u32, String> = raw
        .fl_index
        .tasks
        .iter()
        .map(|t| (t.number, t.part.clone()))
        .collect();
    let guides: BTreeMap<u32, &RawGuideTask> = raw.guides.iter().map(|g| (g.number, g)).collect();
    let mut warnings_hu = Vec::new();
    let mut seen = BTreeSet::new();
    let mut tasks = Vec::new();
    let total = u32::try_from(raw.tasks.len()).unwrap_or(u32::MAX);
    for (i, t) in raw.tasks.iter().enumerate() {
        progress(ExamImportStep::Check, u32::try_from(i).unwrap_or(0), total);
        if t.number == 0 || !seen.insert(t.number) || t.statement_md.trim().is_empty() {
            continue;
        }
        let mut used = BTreeSet::new();
        let mut statement = t.statement_md.clone();
        let mut figures = Vec::new();
        let mut crop_failed = false;
        for f in &t.figures {
            let id = figure_id("", &f.id, &mut used);
            statement = rewrite_ref(&statement, &f.id, &id);
            match fl_crop.crop(f).await {
                Some((png, w, h)) => figures.push(draft_figure(&id, png, w, h, &f.description)),
                None => crop_failed = true,
            }
        }
        // References to figures that could not be cropped would print as empty boxes: drop them.
        statement = drop_dangling_refs(&statement, &figures);
        let statement_md = norm_md(&statement);
        let mut guide = guides.get(&t.number).map(|g| guide_of(g));
        if let (Some(g), Some(raw_g), Some(cropper)) =
            (guide.as_mut(), guides.get(&t.number), ut_crop.as_mut())
        {
            for f in &raw_g.figures {
                let id = figure_id(&format!("ut-{}-", t.number), &f.id, &mut used);
                g.for_each_md_mut(|md| *md = rewrite_ref(md, &f.id, &id));
                match cropper.crop(f).await {
                    Some((png, w, h)) => figures.push(draft_figure(&id, png, w, h, &f.description)),
                    None => crop_failed = true,
                }
            }
            let kept = figures.clone();
            g.for_each_md_mut(|md| *md = drop_dangling_refs(md, &kept));
        }
        let part_points: Vec<DraftPartPoints> = t
            .parts
            .iter()
            .filter_map(|p| {
                sub_label(&p.label).map(|label| DraftPartPoints {
                    label,
                    points: p.points,
                })
            })
            .collect();
        let points = if t.points > 0 {
            t.points
        } else {
            part_points.iter().map(|p| p.points).sum()
        };
        let mut checks = check_task(points, &part_points, guide.as_ref(), has_ut);
        if crop_failed {
            checks.insert(
                0,
                DraftCheck {
                    ok: false,
                    message_hu: "Egy ábrát nem sikerült kivágni; mentés után pótolható.".into(),
                },
            );
        }
        let doc = hm_math_core::doc::from_markdown_math(&statement_md).doc;
        tasks.push(DraftTask {
            number: t.number,
            // The index call sees the whole booklet (A/B headings), so its part wins over the batch's guess.
            exam_part: part_of(
                index_parts.get(&t.number).map_or(t.part.as_str(), String::as_str),
                t.number,
            ),
            statement_md,
            content_doc: doc,
            points,
            part_points,
            answer_labels: t.answer_labels.iter().filter_map(|l| non_empty(l)).collect(),
            figures,
            scoring_guide: guide,
            temakor_fo: branch_of(&t.topic.temakor_fo),
            temakor_al: non_empty(&t.topic.temakor_al),
            evfolyam: u8::try_from(t.topic.evfolyam)
                .ok()
                .filter(|g| (9..=12).contains(g))
                .unwrap_or(12),
            nehezseg: u8::try_from(t.topic.nehezseg)
                .ok()
                .filter(|n| (1..=5).contains(n))
                .unwrap_or(2),
            checks,
            skip: false,
        });
    }
    for n in guides.keys() {
        if !seen.contains(n) {
            warnings_hu.push(format!(
                "A {n}. feladathoz van hivatalos megoldás, de a feladatlapon nem találtuk meg a feladatot."
            ));
        }
    }
    let expected: BTreeSet<u32> = raw.fl_index.tasks.iter().map(|t| t.number).collect();
    for n in expected.difference(&seen) {
        warnings_hu.push(format!("A {n}. feladatot nem sikerült beolvasni."));
    }
    progress(ExamImportStep::Check, total, total);
    Ok(ExamDraft {
        meta,
        grading_notes_md: raw.notes_md.as_deref().and_then(non_empty).map(|n| norm_md(&n)),
        has_guide: has_ut,
        tasks,
        warnings_hu,
        model: raw.model.clone(),
        input_tokens: raw.input_tokens,
        output_tokens: raw.output_tokens,
    })
}

fn draft_figure(id: &str, png: Vec<u8>, w: u32, h: u32, alt: &str) -> DraftFigure {
    DraftFigure {
        id: id.to_string(),
        png_base64: base64::engine::general_purpose::STANDARD.encode(&png),
        width_px: w,
        height_px: h,
        alt_hu: alt.trim().to_string(),
        // Same size as on the exam paper (crops are rendered at CROP_DPI), at most the text width.
        width_mm: (f64::from(w) / f64::from(CROP_DPI) * 25.4).clamp(15.0, 170.0),
    }
}

/// Removes `![…](asset:x)` lines whose figure does not exist.
fn drop_dangling_refs(md: &str, figures: &[DraftFigure]) -> String {
    let known = |id: &str| figures.iter().any(|f| f.id == id);
    md.lines()
        .filter_map(|line| {
            if !line.contains("](asset:") {
                return Some(line.to_string());
            }
            // Each `![alt](asset:id)` (with an optional `{wrap=…}` suffix, ADR-026) on its own: a figure row line
            // (ADR-028) keeps its known figures and loses only the unknown ones. The alt may contain `]` and `(`.
            let mut out = String::new();
            let mut rest = line;
            let mut removed = false;
            while let Some(start) = rest.find("![") {
                let Some(mid) = rest[start..].find("](asset:").map(|m| start + m) else {
                    break;
                };
                let Some(close) = rest[mid..].find(')').map(|e| mid + e) else {
                    break;
                };
                let id = &rest[mid + "](asset:".len()..close];
                let mut end = close + 1;
                if rest[end..].starts_with("{wrap=")
                    && let Some(c) = rest[end..].find('}')
                {
                    end += c + 1;
                }
                out.push_str(&rest[..start]);
                if known(id) {
                    out.push_str(&rest[start..end]);
                } else {
                    removed = true;
                }
                rest = &rest[end..];
            }
            out.push_str(rest);
            if !removed {
                return Some(out);
            }
            // After a removal, single spaces keep the remaining figures one row (ADR-028).
            // The line's indentation stays (a row inside a list item).
            let indent = &line[..line.len() - line.trim_start().len()];
            let tidy = out.split_whitespace().collect::<Vec<_>>().join(" ");
            (!tidy.is_empty()).then(|| format!("{indent}{tidy}"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ------------------------------------------------------------------ pack

fn session_code(s: ExamSession) -> (&'static str, &'static str, &'static str) {
    match s {
        ExamSession::Majus => ("majus", "maj", "május"),
        ExamSession::Oktober => ("oktober", "okt", "október"),
        ExamSession::Februar => ("februar", "feb", "február"),
    }
}

/// `erettsegi-2026-majus-kozep`; other papers of a session get a suffix (`-id`, `-0528`, `-minta1`; ADR-024 §1).
pub fn source_id(m: &ExamMeta) -> String {
    exam_ref::paper_slug(
        m.exam_year,
        Some(m.exam_session),
        m.exam_level,
        m.exam_variant.unwrap_or_default(),
        m.exam_variant_no,
        m.exam_date.as_deref(),
    )
}

/// `Érettségi 2026. május – Középszint`, `Érettségi 2014. május, idegen nyelvű – Középszint` …
pub fn source_title(m: &ExamMeta) -> String {
    exam_ref::paper_title(
        m.exam_year,
        Some(m.exam_session),
        m.exam_level,
        m.exam_variant.unwrap_or_default(),
        m.exam_variant_no,
        m.exam_date.as_deref(),
    )
}

fn part_code(p: ExamPart) -> &'static str {
    match p {
        ExamPart::I => "I.",
        ExamPart::II => "II.",
        ExamPart::IIA => "II/A.",
        ExamPart::IIB => "II/B.",
    }
}

/// Writes the reviewed draft as a Problem Pack v1 (`*.hahnpack.zip`); skipped tasks are left out.
pub fn write_pack(draft: &ExamDraft, created_at: &str) -> Result<Vec<u8>, CommandError> {
    let m = &draft.meta;
    let (session, short, session_hu) = session_code(m.exam_session);
    let (level_short, szint) = match m.exam_level {
        ExamLevel::Kozep => ("k", "kozepszint"),
        ExamLevel::Emelt => ("e", "emelt"),
    };
    let sid = source_id(m);
    let tasks: Vec<&DraftTask> = draft.tasks.iter().filter(|t| !t.skip).collect();
    let mut manifest = json!({
        "schema_version": 1,
        "pack_id": format!("hahn-matek-{sid}"),
        "created_at": (!created_at.is_empty()).then_some(created_at),
        "source": {
            "id": sid,
            "title": source_title(m),
            "short_label": "Érettségi",
            "category": "erettsegi",
            "kind": "erettsegi",
            "authors": "Oktatási Hivatal",
            "grade_hint": 12,
            "exam_year": m.exam_year,
            "exam_session": session,
            "exam_level": match m.exam_level { ExamLevel::Kozep => "kozep", ExamLevel::Emelt => "emelt" },
            "grading_notes_md": draft.grading_notes_md,
        },
        "problem_count": tasks.len(),
    });
    // Paper identity only for papers other than the main one, so main-paper packs stay as before.
    if let Some(src) = manifest.get_mut("source").and_then(Value::as_object_mut) {
        if let Some(v) = m.exam_variant.filter(|v| *v != ExamVariant::Fo) {
            src.insert(
                "exam_variant".into(),
                serde_json::to_value(v).unwrap_or(Value::Null),
            );
        }
        if let Some(d) = &m.exam_date {
            src.insert("exam_date".into(), json!(d));
        }
        if let Some(n) = m.exam_variant_no {
            src.insert("exam_variant_no".into(), json!(n));
        }
    }
    let io = |_| CommandError::Storage;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    let mut lines = String::new();
    for t in &tasks {
        let mut statement = t.statement_md.clone();
        let mut guide = t.scoring_guide.clone();
        let mut assets = Vec::new();
        for f in &t.figures {
            let file = format!("assets/{}-{}-{}.png", m.exam_year, t.number, f.id);
            statement = statement.replace(&format!("(asset:{})", f.id), &format!("({file})"));
            if let Some(g) = guide.as_mut() {
                g.for_each_md_mut(|md| *md = md.replace(&format!("(asset:{})", f.id), &format!("({file})")));
            }
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(&f.png_base64)
                .map_err(|_| CommandError::InvalidInput {
                    field: "figures".into(),
                })?;
            zip.start_file(file.as_str(), opts)
                .map_err(|_| CommandError::Storage)?;
            zip.write_all(&bytes).map_err(io)?;
            assets.push(json!({
                "path": file,
                "role": if f.id.starts_with("ut-") { "solution_figure" } else { "figure" },
                "alt_hu": f.alt_hu,
                "width_mm": (f.width_mm * 10.0).round() / 10.0,
            }));
        }
        let tipus = if t.exam_part == ExamPart::I {
            "beugro"
        } else {
            "temazaro"
        };
        let line = json!({
            "external_id": format!("{}-{short}-{level_short}-{:02}", m.exam_year, t.number),
            "evfolyam": t.evfolyam,
            "szint": szint,
            "temakor_fo": t.temakor_fo.code(),
            "temakor_al": t.temakor_al,
            "nehezseg": t.nehezseg,
            "tipus": tipus,
            "source_ref": format!("{}. {session_hu} {}/{}", m.exam_year, part_code(t.exam_part).trim_end_matches('.'), t.number),
            "chapter_hint": t.temakor_al,
            "exam_part": part_code(t.exam_part),
            "exam_number": t.number,
            "official_points": t.points,
            "ajanlott_pontszam": t.points,
            "cimkek": ["Érettségi"],
            "statement_markdown_math": statement,
            "assets": assets,
            "scoring_guide": guide,
            "solution_origin": guide.as_ref().map(|_| "official"),
        });
        lines.push_str(&line.to_string());
        lines.push('\n');
    }
    zip.start_file("manifest.json", opts)
        .map_err(|_| CommandError::Storage)?;
    zip.write_all(manifest.to_string().as_bytes()).map_err(io)?;
    zip.start_file("problems.jsonl", opts)
        .map_err(|_| CommandError::Storage)?;
    zip.write_all(lines.as_bytes()).map_err(io)?;
    let cursor = zip.finish().map_err(|_| CommandError::Storage)?;
    Ok(cursor.into_inner())
}

/// A one-version worksheet holding the given bank problems as sheet items (snapshot copies, like "Átmásolás a
/// lapra") — used by the CLI preview of an imported exam.
pub fn worksheet_from_problems(
    title: &str,
    problems: &[hm_store::model::Problem],
) -> hm_store::model::Worksheet {
    let mut doc = hm_store::model::WorksheetDoc::default();
    doc.groups[0].items = problems.iter().map(crate::convert::item_from_problem).collect();
    hm_store::model::Worksheet {
        id: None,
        uuid: uuid::Uuid::now_v7().to_string(),
        title: title.to_string(),
        doc_type: hm_store::model::DocType::Gyakorlo,
        doc,
        is_draft: true,
        updated_at: None,
    }
}

#[cfg(test)]
#[path = "erettsegi_tests.rs"]
mod tests;
