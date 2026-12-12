//! Shared ingestion service (ADR-010, ADR-011): both the Telegram worker and the desktop photo drop create jobs and
//! run them through `received → preprocessed → ocr_running → awaiting_review | failed`.
//!
//! Offline or missing AI key never loses a photo: the job stays `preprocessed` with a Hungarian waiting note and
//! [`Ingestor::retry_pending`] (called periodically by the worker) picks it up when the AI is reachable again.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use hm_ai::figure_redraw::Redraw;
use hm_ai::ocr::OcrDraft;
use hm_ai::{AiError, Router};
use hm_math_core::{doc, fold};
use hm_store::inbox::{InboxRow, JobSource, JobStatus, NewInboxJob};
use hm_store::model::{Figure, Source, Szint, TemakorFo, Tipus};
use hm_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::enhance::{self, EnhanceError};
use crate::figure_claim::{ClaimState, FigureClaims, RedrawFallback};
use crate::util::{now_rfc3339, sha256_hex};
use crate::{CaptureEvent, EventFn};

/// Waiting notes (teacher-facing). The first two are retried automatically; the others need a teacher action.
pub const WAITING_OFFLINE_HU: &str = "Feldolgozom, amint lesz internet.";
pub const WAITING_KEY_HU: &str =
    "Feldolgozom, amint megadod a mesterséges intelligencia kulcsát a Beállításokban.";
const KEY_REJECTED_HU: &str =
    "A mesterséges intelligencia kulcsát elutasították. Ellenőrizd a Beállításokban, majd próbáld újra.";
const NO_VISION_HU: &str =
    "A kiválasztott modell nem tud képet olvasni. Válassz másikat a Beállításokban, majd próbáld újra.";
const MODEL_MISSING_HU: &str = "A beállított modell nem található. Ellenőrizd a Beállításokban.";
const OCR_FAILED_HU: &str =
    "A kép beolvasása most nem sikerült. Próbáld újra, vagy írd be a feladatot kézzel.";
const UNREADABLE_HU: &str = "A kép nem olvasható. Készíts új fotót, és küldd el újra.";

/// Vision OCR backend. Implemented for [`hm_ai::Router`]; tests and `hm-app` plug in their own.
#[async_trait]
pub trait OcrEngine: Send + Sync {
    async fn recognize(
        &self,
        png: Vec<u8>,
        teacher_hint: Option<String>,
        sources: Vec<String>,
    ) -> Result<OcrDraft, AiError>;

    /// Redraws a cleaned photo of a figure as an editable figure. Engines without it keep the photo.
    async fn redraw(&self, _png: Vec<u8>) -> Result<Redraw, AiError> {
        Ok(Redraw::NotDrawable)
    }
}

#[async_trait]
impl OcrEngine for Router {
    async fn recognize(
        &self,
        png: Vec<u8>,
        teacher_hint: Option<String>,
        sources: Vec<String>,
    ) -> Result<OcrDraft, AiError> {
        hm_ai::ocr::run_ocr(self, png, teacher_hint.as_deref(), &sources).await
    }

    async fn redraw(&self, png: Vec<u8>) -> Result<Redraw, AiError> {
        hm_ai::figure_redraw::redraw_figure(self, png).await
    }
}

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Not a decodable image.
    #[error("image unreadable")]
    Unreadable,
    #[error("file error")]
    Io(#[from] std::io::Error),
    #[error("background task failed")]
    Task,
}

/// Tier 1 metadata suggestion mapped onto the bank vocabulary (mirrors the IPC `SuggestedMeta`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SuggestedMeta {
    pub evfolyam: Option<u8>,
    pub szint: Option<Szint>,
    pub temakor_fo: Option<TemakorFo>,
    pub temakor_al: Option<String>,
    pub nehezseg: Option<u8>,
    pub tipus: Option<Tipus>,
    pub source_id: Option<String>,
    pub source_ref: Option<String>,
}

/// What is stored in `inbox_jobs.ocr_result` (same JSON shape as the IPC `InboxOcr`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrResult {
    pub statement_doc: Value,
    pub figures: Vec<Figure>,
    pub suggested: SuggestedMeta,
    pub confidence: f32,
    pub notation_warnings: Vec<String>,
}

/// How one processing attempt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// `awaiting_review`.
    Reviewed,
    /// Stays `preprocessed` (offline / no key).
    Deferred,
    Failed,
}

pub struct Ingestor {
    store: Arc<Mutex<Store>>,
    assets_dir: PathBuf,
    ocr: Arc<dyn OcrEngine>,
    events: EventFn,
    /// One OCR call at a time (rate limits, old laptops).
    work: tokio::sync::Mutex<()>,
    /// Editor placeholders waiting for the next Telegram photo („Ábra fotóról”).
    figure_claims: Arc<FigureClaims>,
}

impl std::fmt::Debug for Ingestor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ingestor")
            .field("assets_dir", &self.assets_dir)
            .finish_non_exhaustive()
    }
}

fn is_retryable_note(note: Option<&str>) -> bool {
    matches!(note, None | Some(WAITING_OFFLINE_HU) | Some(WAITING_KEY_HU))
}

impl Ingestor {
    pub fn new(
        store: Arc<Mutex<Store>>,
        assets_dir: PathBuf,
        ocr: Arc<dyn OcrEngine>,
        events: EventFn,
    ) -> Self {
        Self {
            store,
            assets_dir,
            ocr,
            events,
            work: tokio::sync::Mutex::new(()),
            figure_claims: Arc::new(FigureClaims::default()),
        }
    }

    /// Shares the editor's figure claims with this ingestor (the worker routes a claimed photo there).
    #[must_use]
    pub fn with_figure_claims(mut self, claims: Arc<FigureClaims>) -> Self {
        self.figure_claims = claims;
        self
    }

    pub fn figure_claims(&self) -> &Arc<FigureClaims> {
        &self.figure_claims
    }

    pub fn assets_dir(&self) -> &std::path::Path {
        &self.assets_dir
    }

    /// The AI redraw of a picture prepared with [`enhance::ai_view`].
    pub async fn redraw(&self, png: Vec<u8>) -> Result<Redraw, AiError> {
        self.ocr.redraw(png).await
    }

    /// Fills a taken figure claim from photo bytes: the cleaned photo first, then the AI redraw into an editable
    /// figure; the cleaned photo stays the figure when the redraw is not possible. Returns the final state, `None`
    /// when the editor closed the placeholder meanwhile (nothing was inserted).
    ///
    /// Does not take the OCR turn: a redraw can take half a minute and must not hold up the inbox.
    pub async fn fill_figure_claim(&self, claim: &str, bytes: Vec<u8>) -> Option<ClaimState> {
        let assets = self.assets_dir.clone();
        let cleaned = tokio::task::spawn_blocking(move || save_photo_figure(&assets, &bytes)).await;
        let state = match cleaned {
            Ok(Ok((photo, png))) => match self.ocr.redraw(png).await {
                Ok(Redraw::Figure(spec)) => {
                    if let Figure::Asset { path, .. } = &photo {
                        let _ = std::fs::remove_file(self.asset_path(path));
                    }
                    let fig = Figure::Parametric {
                        id: uuid::Uuid::now_v7().to_string(),
                        spec: *spec,
                        width_mm: None,
                    };
                    ClaimState::Ready(Box::new(fig), None)
                }
                Ok(Redraw::NotDrawable) => {
                    ClaimState::Ready(Box::new(photo), Some(RedrawFallback::NotDrawable))
                }
                Err(e) => ClaimState::Ready(Box::new(photo), Some(fallback_for(&e))),
            },
            _ => ClaimState::Failed,
        };
        if self.figure_claims.finish(claim, state.clone()) {
            return Some(state);
        }
        if let ClaimState::Ready(fig, _) = &state
            && let Figure::Asset { path, .. } = fig.as_ref()
        {
            let _ = std::fs::remove_file(self.asset_path(path));
        }
        None
    }

    pub fn emit(&self, e: CaptureEvent) {
        (self.events)(e);
    }

    pub fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> hm_store::Result<T>) -> Result<T, IngestError> {
        let mut guard = self.store.lock().map_err(|_| IngestError::Task)?;
        Ok(f(&mut guard)?)
    }

    pub fn asset_path(&self, rel: &str) -> PathBuf {
        self.assets_dir.join(rel)
    }

    /// Writes the untouched original under `assets/inbox/` and returns its path relative to `assets/`.
    pub fn store_raw(&self, job_id: &str, bytes: &[u8]) -> Result<String, IngestError> {
        let ext = enhance::extension_for(bytes).ok_or(IngestError::Unreadable)?;
        let rel = format!("inbox/{job_id}_raw.{ext}");
        let full = self.asset_path(&rel);
        if let Some(dir) = full.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(full, bytes)?;
        Ok(rel)
    }

    /// Desktop drop: validates the image, stores the original and creates the job (`sha256:<bytes>` key).
    /// Dropping the same file twice returns the existing job (a discarded one is brought back).
    pub fn ingest_desktop(&self, bytes: &[u8]) -> Result<InboxRow, IngestError> {
        if !enhance::is_decodable(bytes) {
            return Err(IngestError::Unreadable);
        }
        let key = format!("sha256:{}", sha256_hex(bytes));
        if let Some(existing) = self.with_store(|s| s.find_inbox_job_by_key(&key))? {
            if existing.status == JobStatus::Discarded {
                self.with_store(|s| s.set_inbox_status(&existing.job_id, JobStatus::Received, None))?;
                self.emit(CaptureEvent::InboxChanged);
                return self.with_store(|s| s.get_inbox_job(&existing.job_id));
            }
            return Ok(existing);
        }
        let job_id = uuid::Uuid::now_v7().to_string();
        let raw = self.store_raw(&job_id, bytes)?;
        let job = NewInboxJob {
            job_id: job_id.clone(),
            idempotency_key: key,
            source: JobSource::DesktopFileDrop,
            batch_id: None,
            received_at: now_rfc3339(),
            teacher_hint: None,
            raw_image_path: raw,
        };
        self.with_store(|s| s.insert_inbox_job(&job).map(|_| ()))?;
        self.emit(CaptureEvent::InboxChanged);
        self.with_store(|s| s.get_inbox_job(&job_id))
    }

    /// `received → preprocessed`: writes `<job>_enhanced.png`. `Ok(false)` when the original is not an image
    /// (job set to `failed` with a Hungarian note).
    pub async fn preprocess(&self, job_id: &str) -> Result<bool, IngestError> {
        let row = self.with_store(|s| s.get_inbox_job(job_id))?;
        let raw_path = self.asset_path(&row.raw_image_path);
        let enhanced = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, EnhanceError> {
            let bytes = std::fs::read(raw_path).map_err(|_| EnhanceError::Unreadable)?;
            enhance::encode_png(&enhance::enhance_page(&bytes)?)
        })
        .await
        .map_err(|_| IngestError::Task)?;
        match enhanced {
            Ok(png) => {
                let rel = format!("inbox/{job_id}_enhanced.png");
                std::fs::write(self.asset_path(&rel), png)?;
                self.with_store(|s| s.set_inbox_enhanced(job_id, &rel))?;
                self.emit(CaptureEvent::InboxChanged);
                Ok(true)
            }
            Err(_) => {
                self.with_store(|s| s.set_inbox_status(job_id, JobStatus::Failed, Some(UNREADABLE_HU)))?;
                self.emit(CaptureEvent::InboxChanged);
                Ok(false)
            }
        }
    }

    /// Preprocessing (if still needed) followed by OCR.
    pub async fn process_job(&self, job_id: &str) -> Result<Outcome, IngestError> {
        let row = self.with_store(|s| s.get_inbox_job(job_id))?;
        if row.enhanced_image_path.is_none() && !self.preprocess(job_id).await? {
            return Ok(Outcome::Failed);
        }
        self.recognize(job_id).await
    }

    /// Manual „Újra” on a failed / waiting job.
    pub async fn retry_job(&self, job_id: &str) -> Result<Outcome, IngestError> {
        let row = self.with_store(|s| s.get_inbox_job(job_id))?;
        let status = if row.enhanced_image_path.is_some() {
            JobStatus::Preprocessed
        } else {
            JobStatus::Received
        };
        self.with_store(|s| s.set_inbox_status(job_id, status, None))?;
        self.process_job(job_id).await
    }

    async fn recognize(&self, job_id: &str) -> Result<Outcome, IngestError> {
        let _turn = self.work.lock().await;
        let row = self.with_store(|s| s.get_inbox_job(job_id))?;
        let Some(enhanced_rel) = row.enhanced_image_path.clone() else {
            return Ok(Outcome::Failed);
        };
        let png = std::fs::read(self.asset_path(&enhanced_rel))?;
        let sources = self.with_store(|s| s.list_sources())?;
        self.with_store(|s| s.set_inbox_status(job_id, JobStatus::OcrRunning, None))?;
        self.emit(CaptureEvent::InboxChanged);
        let hints: Vec<String> = sources.iter().map(|s| s.title.clone()).collect();
        let outcome = match self
            .ocr
            .recognize(png.clone(), row.teacher_hint.clone(), hints)
            .await
        {
            Ok(draft) => {
                let assets = self.assets_dir.clone();
                let (job, hint) = (job_id.to_string(), row.teacher_hint.clone());
                let result = tokio::task::spawn_blocking(move || {
                    build_result(&draft, &png, &assets, &job, &sources, hint.as_deref())
                })
                .await
                .map_err(|_| IngestError::Task)?;
                let json = serde_json::to_value(&result).map_err(|_| IngestError::Task)?;
                self.with_store(|s| s.set_inbox_ocr_result(job_id, &json))?;
                Outcome::Reviewed
            }
            Err(e) => {
                let (status, note, outcome) = match e {
                    AiError::Offline | AiError::Timeout | AiError::Server | AiError::Quota { .. } => {
                        (JobStatus::Preprocessed, WAITING_OFFLINE_HU, Outcome::Deferred)
                    }
                    AiError::KeyMissing => (JobStatus::Preprocessed, WAITING_KEY_HU, Outcome::Deferred),
                    AiError::InvalidKey => (JobStatus::Preprocessed, KEY_REJECTED_HU, Outcome::Deferred),
                    AiError::ModelLacksVision => (JobStatus::Preprocessed, NO_VISION_HU, Outcome::Deferred),
                    AiError::ModelNotFound => (JobStatus::Failed, MODEL_MISSING_HU, Outcome::Failed),
                    AiError::BadResponse => (JobStatus::Failed, OCR_FAILED_HU, Outcome::Failed),
                };
                self.with_store(|s| s.set_inbox_status(job_id, status, Some(note)))?;
                outcome
            }
        };
        self.emit(CaptureEvent::InboxChanged);
        Ok(outcome)
    }

    /// Startup recovery: a job left in `ocr_running` by a crash goes back to `preprocessed`.
    pub fn recover_interrupted(&self) -> Result<(), IngestError> {
        let stale = self.with_store(|s| s.list_inbox_jobs_by_status(JobStatus::OcrRunning))?;
        for job in stale {
            self.with_store(|s| s.set_inbox_status(&job.job_id, JobStatus::Preprocessed, None))?;
        }
        Ok(())
    }

    /// Processes jobs that are waiting for connectivity / a key (or were left `received` by a crash).
    /// Returns how many finished as `awaiting_review`; Telegram ones raise `Ready` once.
    pub async fn retry_pending(&self) -> Result<u32, IngestError> {
        let mut waiting = self.with_store(|s| s.list_inbox_jobs_by_status(JobStatus::Received))?;
        waiting.extend(
            self.with_store(|s| s.list_inbox_jobs_by_status(JobStatus::Preprocessed))?
                .into_iter()
                .filter(|j| is_retryable_note(j.error_message_hu.as_deref())),
        );
        let (mut reviewed, mut telegram) = (0u32, 0u32);
        for job in waiting {
            if self.process_job(&job.job_id).await? == Outcome::Reviewed {
                reviewed += 1;
                if job.source == JobSource::TelegramBot {
                    telegram += 1;
                }
            }
        }
        if telegram > 0 {
            self.emit(CaptureEvent::Ready {
                count: telegram,
                source: JobSource::TelegramBot,
            });
        }
        Ok(reviewed)
    }
}

// ------------------------------------------------------------------ photo → figure („Ábra fotóról”)

/// Alt text of a figure made from a photo.
pub const PHOTO_FIGURE_ALT_HU: &str = "Fotóról beillesztett ábra";
/// Print width of a figure made from a photo, in millimetres.
pub const PHOTO_FIGURE_WIDTH_MM: f64 = 70.0;

/// Turns a photo or picture into the fallback figure and the picture the AI redraw looks at. A phone photo of
/// paper is cleaned ([`enhance::photo_figure`]: binarized, trimmed); a picture that is already clean (screenshot,
/// scan, Word figure) is kept as it is. Written to `assets/photos/<uuid>.png`. Returns the figure and the AI view
/// ([`enhance::ai_view`]). Blocking (image work): call it from `spawn_blocking`.
pub fn save_photo_figure(
    assets_dir: &std::path::Path,
    bytes: &[u8],
) -> Result<(Figure, Vec<u8>), IngestError> {
    let unreadable = |_| IngestError::Unreadable;
    let png = if enhance::is_clean_picture(bytes).map_err(unreadable)? {
        enhance::as_png(bytes).map_err(unreadable)?
    } else {
        enhance::encode_png(&enhance::photo_figure(bytes).map_err(unreadable)?).map_err(unreadable)?
    };
    let view = enhance::ai_view(bytes).map_err(unreadable)?;
    let id = uuid::Uuid::now_v7().to_string();
    let rel = format!("photos/{id}.png");
    std::fs::create_dir_all(assets_dir.join("photos"))?;
    std::fs::write(assets_dir.join(&rel), &png)?;
    let fig = Figure::Asset {
        id,
        path: rel,
        mime: "image/png".to_string(),
        alt_hu: Some(PHOTO_FIGURE_ALT_HU.to_string()),
        width_mm: Some(PHOTO_FIGURE_WIDTH_MM),
    };
    Ok((fig, view))
}

pub fn fallback_for(e: &AiError) -> RedrawFallback {
    match e {
        AiError::KeyMissing | AiError::InvalidKey | AiError::ModelLacksVision | AiError::ModelNotFound => {
            RedrawFallback::NoKey
        }
        AiError::Offline | AiError::Timeout | AiError::Server | AiError::Quota { .. } => {
            RedrawFallback::Offline
        }
        AiError::BadResponse => RedrawFallback::Failed,
    }
}

// ------------------------------------------------------------------ OCR draft → stored result

fn map_szint(s: &str) -> Option<Szint> {
    let f = fold(s);
    if f.contains("emelt") {
        Some(Szint::Emelt)
    } else if f.contains("kozep") {
        Some(Szint::Kozepszint)
    } else {
        None
    }
}

fn map_temakor(s: &str) -> Option<TemakorFo> {
    let f = fold(s);
    TemakorFo::ALL
        .into_iter()
        .find(|t| fold(t.code()) == f || fold(t.label_hu()) == f)
}

fn map_tipus(s: &str) -> Option<Tipus> {
    match fold(s).as_str() {
        "gyakorlo" => Some(Tipus::Gyakorlo),
        "temazaro" => Some(Tipus::Temazaro),
        "beugro" => Some(Tipus::Beugro),
        _ => None,
    }
}

fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Matches free text (OCR source hint, teacher caption) against the `sources` registry. A source needs an id /
/// short-label hit, or at least two distinct title words (e.g. „Sokszínű” + „11”); ties are not guessed.
pub fn match_source(sources: &[Source], texts: &[&str]) -> Option<String> {
    let hay_words = words(&texts.join(" "));
    let hay = fold(&texts.join(" "));
    if hay_words.is_empty() {
        return None;
    }
    let mut best: Option<(u32, &Source)> = None;
    let mut tie = false;
    for s in sources {
        let mut score = 0u32;
        if hay.contains(&fold(&s.id)) {
            score += 10;
        }
        let label = fold(s.short_label.trim());
        if label.chars().count() >= 3 && hay.contains(&label) {
            score += 6;
        }
        let mut seen = std::collections::HashSet::new();
        for w in words(&s.title) {
            let usable = w.chars().all(|c| c.is_ascii_digit()) || w.chars().count() >= 4;
            if usable && seen.insert(w.clone()) && hay_words.contains(&w) {
                score += 1;
            }
        }
        if score < 2 {
            continue;
        }
        match best {
            Some((b, _)) if score < b => {}
            Some((b, _)) if score == b => tie = true,
            _ => {
                best = Some((score, s));
                tie = false;
            }
        }
    }
    best.filter(|_| !tie).map(|(_, s)| s.id.clone())
}

/// `84/3`-style reference in free text.
fn find_ref(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|t| t.trim_matches(|c: char| !c.is_ascii_digit() && c != '/'))
        .find(|t| {
            t.split_once('/').is_some_and(|(a, b)| {
                !a.is_empty()
                    && !b.is_empty()
                    && a.bytes().all(|c| c.is_ascii_digit())
                    && b.bytes().all(|c| c.is_ascii_digit())
            })
        })
        .map(str::to_string)
}

/// Turns the validated OCR draft into the stored result: Markdown-math → Tiptap through the shared normalizer,
/// figure crops written under `assets/inbox/`, metadata mapped onto the bank vocabulary, source matched.
pub fn build_result(
    draft: &OcrDraft,
    enhanced_png: &[u8],
    assets_dir: &std::path::Path,
    job_id: &str,
    sources: &[Source],
    teacher_hint: Option<&str>,
) -> OcrResult {
    let normalized = doc::from_markdown_math(&draft.statement_markdown_math);
    let mut notation_warnings: Vec<String> = Vec::new();
    for w in &normalized.warnings {
        if !notation_warnings.contains(&w.message_hu) {
            notation_warnings.push(w.message_hu.clone());
        }
    }

    let mut figures = Vec::new();
    if !draft.detected_diagrams.is_empty()
        && let Ok(page) = image::load_from_memory(enhanced_png).map(|i| i.to_luma8())
    {
        {
            for (i, d) in draft.detected_diagrams.iter().enumerate() {
                let Ok(fig) = enhance::figure_binarized(&page, d.bbox_norm) else {
                    continue;
                };
                let Ok(png) = enhance::encode_png(&fig) else {
                    continue;
                };
                let rel = format!("inbox/{job_id}_fig{}.png", i + 1);
                let written = std::fs::create_dir_all(assets_dir.join("inbox"))
                    .and_then(|()| std::fs::write(assets_dir.join(&rel), png));
                if written.is_ok() {
                    figures.push(Figure::Asset {
                        id: format!("fig{}", i + 1),
                        path: rel,
                        mime: "image/png".to_string(),
                        alt_hu: Some("Kézzel rajzolt ábra".to_string()),
                        width_mm: None,
                    });
                }
            }
        }
    }

    let s = &draft.suggested;
    let temakor_fo = s.temakor_fo.as_deref().and_then(map_temakor);
    let temakor_al = s.temakor_al.as_deref().and_then(|t| {
        let f = fold(t);
        temakor_fo.and_then(|fo| {
            let candidates = hm_store::nat_subtopics(fo);
            if let Some(c) = candidates.iter().find(|c| fold(c) == f) {
                return Some((*c).to_string());
            }
            // The model often abbreviates ("Másodfokú egyenletek"): accept a unique containment match.
            let loose: Vec<_> = candidates
                .iter()
                .filter(|c| f.chars().count() >= 5 && (fold(c).contains(&f) || f.contains(&fold(c))))
                .collect();
            (loose.len() == 1).then(|| (*loose[0]).to_string())
        })
    });
    let mut texts: Vec<&str> = Vec::new();
    texts.extend(s.source_hint.as_deref());
    texts.extend(teacher_hint);
    let source_ref = s.source_ref.clone().or_else(|| teacher_hint.and_then(find_ref));
    OcrResult {
        statement_doc: normalized.doc,
        figures,
        suggested: SuggestedMeta {
            evfolyam: s.evfolyam,
            szint: s.szint.as_deref().and_then(map_szint),
            temakor_fo,
            temakor_al,
            nehezseg: s.nehezseg,
            tipus: s.tipus.as_deref().and_then(map_tipus),
            source_id: match_source(sources, &texts),
            source_ref,
        },
        confidence: draft.confidence,
        notation_warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hm_store::model::{SourceCategory, SourceKind};

    fn source(id: &str, title: &str, short: &str) -> Source {
        Source {
            id: id.into(),
            title: title.into(),
            short_label: short.into(),
            category: SourceCategory::Tankonyv,
            kind: SourceKind::Textbook,
            authors: None,
            grade_hint: None,
            edition_year: None,
            isbn: None,
            exam_year: None,
            exam_session: None,
            exam_level: None,
            exam_variant: None,
            exam_date: None,
            exam_variant_no: None,
            problem_count: 0,
        }
    }

    #[test]
    fn matches_textbook_and_exam_sources() {
        let sources = vec![
            source("sokszinu-mat-10", "Sokszínű matematika 10.", "Sokszínű 10."),
            source("sokszinu-mat-11", "Sokszínű matematika 11.", "Sokszínű 11."),
            source(
                "erettsegi-2011-majus-kozep",
                "Érettségi 2011. május (középszint)",
                "Ér. 2011/máj.",
            ),
            source("sajat-feladatok", "Saját feladatok", "Saját"),
        ];
        assert_eq!(
            match_source(&sources, &["Sokszínű 11. 84/3"]).as_deref(),
            Some("sokszinu-mat-11")
        );
        assert_eq!(
            match_source(&sources, &["2011 május érettségi"]).as_deref(),
            Some("erettsegi-2011-majus-kozep")
        );
        assert_eq!(
            match_source(&sources, &["Sokszínű matematika"]),
            None,
            "tie is not guessed"
        );
        assert_eq!(match_source(&sources, &["valami más"]), None);
        assert_eq!(
            match_source(&sources, &["saját feladat a táblára"]).as_deref(),
            Some("sajat-feladatok")
        );
        assert_eq!(find_ref("Sokszínű 11. 84/3 feladat").as_deref(), Some("84/3"));
        assert_eq!(find_ref("nincs"), None);
    }

    #[test]
    fn vocabulary_mapping_is_accent_insensitive() {
        assert_eq!(map_szint("Emelt szint"), Some(Szint::Emelt));
        assert_eq!(map_szint("középszint"), Some(Szint::Kozepszint));
        assert_eq!(map_tipus("Témazáró"), Some(Tipus::Temazaro));
        assert_eq!(map_temakor("geometria"), Some(TemakorFo::Geometria));
        assert_eq!(
            map_temakor(TemakorFo::FuggvenyekAnalizis.label_hu()),
            Some(TemakorFo::FuggvenyekAnalizis)
        );
        assert_eq!(
            map_temakor("fuggvenyek_analizis"),
            Some(TemakorFo::FuggvenyekAnalizis)
        );
    }
}
