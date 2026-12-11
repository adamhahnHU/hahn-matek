//! Problem Pack v1 importer (`*.hahnpack.zip`, SPEC §8, ADR-006).
//!
//! Guarantees: manifest validation (`schema_version == 1`), source upsert, per-line validation with Hungarian
//! reasons, math normalization through `hm-math-core` (INV-02), figure registration (pack assets copied
//! content-addressed by sha256, parametric `diagrams[]`), the ADR-006 dedup rules, one transaction per pack,
//! progress every 50 lines and a Hungarian summary sentence.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::model::{
    ExamLevel, ExamPart, ExamSession, ExamVariant, Figure, ProblemInput, ScoringGuide, SolutionOrigin,
    Source, SourceCategory, SourceKind, Szint, TemakorFo, Tipus,
};
use crate::problems::{find_by_hash, insert_prepared, prepare, update_prepared};
use crate::sources::{is_valid_slug, upsert_source, validate_source};
use crate::{Result, Store, StoreError, sha256_hex};

/// Progress is reported after every this many lines (and once at the end).
pub const PROGRESS_EVERY: u32 = 50;
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const MAX_LINES_BYTES: u64 = 256 << 20;
const MAX_ASSET_BYTES: u64 = 20 << 20;

// ------------------------------------------------------------------ errors & results

/// Fatal pack errors (nothing is committed). Hungarian copy via [`PackError::message_hu`].
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PackError {
    #[error("file is not a readable zip archive")]
    Unreadable,
    #[error("missing archive entry {name}")]
    MissingEntry { name: String },
    #[error("unsupported schema version {found}")]
    UnsupportedVersion { found: i64 },
    #[error("invalid manifest")]
    InvalidManifest { reason_hu: String },
    #[error("assets could not be written")]
    AssetWrite,
}

impl PackError {
    /// Teacher-facing Hungarian message.
    pub fn message_hu(&self) -> String {
        match self {
            PackError::Unreadable => "A fájl nem olvasható be feladatcsomagként.".into(),
            PackError::MissingEntry { .. } => {
                "A feladatcsomag hiányos: hiányzik belőle egy kötelező rész.".into()
            }
            PackError::UnsupportedVersion { .. } => {
                "Ez a feladatcsomag egy újabb programverzióhoz készült.".into()
            }
            PackError::InvalidManifest { reason_hu } => {
                format!("A feladatcsomag adatlapja hibás: {reason_hu}")
            }
            PackError::AssetWrite => "Az ábrák mentése nem sikerült a számítógépre.".into(),
        }
    }
}

/// Outcome of one pack import.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportSummary {
    pub source_id: String,
    pub inserted: u32,
    pub updated: u32,
    /// `(line, existing problem id)` — exact re-imports and content duplicates.
    pub skipped_duplicates: Vec<(u32, i32)>,
    /// `(line, problem id)` — the pack changed a problem the teacher had edited; the local version was kept.
    pub kept_local: Vec<(u32, i32)>,
    /// `(line, Hungarian reason)`.
    pub invalid: Vec<(u32, String)>,
    /// `(line, Hungarian message)`; line 0 = the pack as a whole.
    pub warnings: Vec<(u32, String)>,
    /// e.g. "632 új feladat betöltve (8 már szerepelt a bankban)".
    pub summary_hu: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportProgress {
    pub done: u32,
    pub total: u32,
}

/// What to do with a pack problem that already exists in the bank (same pack identity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicatePolicy {
    /// ADR-006 rules: exact re-imports are skipped, unchanged problems updated, local edits kept.
    #[default]
    Skip,
    /// Overwrite with the pack's version, also problems the teacher edited locally.
    Update,
    /// Keep the bank's version and insert the pack's version as an additional problem (fresh identity: the
    /// external id gets a `~2`, `~3` … suffix). Exact re-imports are still skipped.
    KeepBoth,
}

/// Import switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ImportOptions {
    pub on_duplicate: DuplicatePolicy,
    /// Run every check and dedup decision, then roll back: nothing is written (database or asset files).
    pub dry_run: bool,
}

/// Dry-run result of a pack ([`preview_pack_zip`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PackPreview {
    pub pack_id: String,
    pub source_id: String,
    pub source_title: String,
    pub source_is_new: bool,
    /// Non-empty lines in `problems.jsonl`.
    pub problem_count: u32,
    /// Would be inserted (with the default [`DuplicatePolicy::Skip`]).
    pub new_count: u32,
    /// Already in the bank: exact re-imports, content duplicates, updates of unchanged problems and local edits.
    pub duplicate_count: u32,
    /// Part of `duplicate_count`: unchanged problems that would be updated to the pack's newer version.
    pub update_count: u32,
    /// Part of `duplicate_count`: problems the teacher edited (kept with the default policy).
    pub kept_local_count: u32,
    pub invalid: Vec<(u32, String)>,
    pub warnings: Vec<(u32, String)>,
}

// ------------------------------------------------------------------ pack contract types

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PackManifest {
    pub schema_version: i64,
    pub pack_id: String,
    #[serde(default)]
    pub created_at: Option<String>,
    pub source: PackSource,
    #[serde(default)]
    pub problem_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PackSource {
    pub id: String,
    pub title: String,
    pub short_label: String,
    pub category: SourceCategory,
    pub authors: Option<String>,
    pub grade_hint: Option<u8>,
    pub edition_year: Option<String>,
    pub isbn: Option<String>,
    pub kind: Option<SourceKind>,
    pub exam_year: Option<u16>,
    pub exam_session: Option<ExamSession>,
    pub exam_level: Option<ExamLevel>,
    /// Érettségi paper identity (ADR-024 §1); absent in packs written before it.
    #[serde(default)]
    pub exam_variant: Option<ExamVariant>,
    #[serde(default)]
    pub exam_date: Option<String>,
    #[serde(default)]
    pub exam_variant_no: Option<u8>,
    /// Érettségi: the útmutató's general grading rules (Markdown-math, ADR-020).
    #[serde(default)]
    pub grading_notes_md: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct PackProblem {
    external_id: String,
    evfolyam: u8,
    szint: Szint,
    temakor_fo: TemakorFo,
    temakor_al: Option<String>,
    /// Position in the topic tree below the `temakor_fo` branch (ADR-025 §5).
    #[serde(default)]
    topic_path: Vec<String>,
    nehezseg: u8,
    tipus: Tipus,
    source_ref: Option<String>,
    chapter_hint: Option<String>,
    ajanlott_pontszam: Option<u32>,
    #[serde(default)]
    cimkek: Vec<String>,
    statement_markdown_math: Option<String>,
    statement_doc: Option<Value>,
    solution_markdown_math: Option<String>,
    solution_doc: Option<Value>,
    #[serde(default)]
    assets: Vec<PackAssetRef>,
    exam_part: Option<ExamPart>,
    exam_number: Option<u32>,
    official_points: Option<u32>,
    #[serde(default)]
    diagrams: Vec<PackDiagram>,
    /// Official scoring guide (ADR-020); its Markdown may reference pack assets (`![…](assets/x.png)`).
    #[serde(default)]
    scoring_guide: Option<ScoringGuide>,
    #[serde(default)]
    solution_origin: Option<SolutionOrigin>,
}

#[derive(Debug, Clone, Deserialize)]
struct PackAssetRef {
    path: String,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    alt_hu: Option<String>,
    /// Print width in millimetres (e.g. the size on the original exam paper, ADR-020).
    #[serde(default)]
    width_mm: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
struct PackDiagram {
    id: String,
    spec: Value,
    width_mm: Option<f64>,
}

/// Where imported pack assets are copied: `<root>/<subdir>/<sha256>.<ext>`; figure paths are relative to `root`
/// (the data directory's `assets/` folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetTarget {
    pub root: PathBuf,
    pub subdir: String,
}

impl AssetTarget {
    /// Regular packs: `assets/packs/`.
    pub fn packs(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            subdir: "packs".into(),
        }
    }
}

/// Reads a file of the pack by its archive path (`assets/x.png`); `Ok(None)` when absent.
pub type AssetReader<'a> = dyn FnMut(&str) -> std::io::Result<Option<Vec<u8>>> + 'a;

// ------------------------------------------------------------------ entry points

/// Parses and validates `manifest.json`.
pub fn parse_manifest(text: &str) -> std::result::Result<PackManifest, PackError> {
    let text = text.trim_start_matches('\u{feff}');
    let raw: Value = serde_json::from_str(text).map_err(|_| PackError::InvalidManifest {
        reason_hu: "az adatlap nem értelmezhető.".into(),
    })?;
    match raw.get("schema_version").and_then(Value::as_i64) {
        Some(1) => {}
        Some(v) if v > 1 => return Err(PackError::UnsupportedVersion { found: v }),
        _ => {
            return Err(PackError::InvalidManifest {
                reason_hu: "hiányzik vagy érvénytelen a formátumverzió.".into(),
            });
        }
    }
    if let Some(reason_hu) = check_manifest_source(raw.get("source")) {
        return Err(PackError::InvalidManifest {
            reason_hu: reason_hu.into(),
        });
    }
    let m: PackManifest = serde_json::from_value(raw).map_err(|_| PackError::InvalidManifest {
        reason_hu: "a forrás (könyv) adatai hiányosak vagy hibásak.".into(),
    })?;
    if !is_valid_slug(&m.pack_id) {
        return Err(PackError::InvalidManifest {
            reason_hu: "a csomag azonosítója érvénytelen.".into(),
        });
    }
    Ok(m)
}

/// Schema checks of `manifest.source` with precise Hungarian reasons (JSON Schema semantics of
/// `docs/schemas/hahnpack-v1.schema.json`, incl. the Addendum A fields).
fn check_manifest_source(source: Option<&Value>) -> Option<&'static str> {
    let Some(src) = source.and_then(Value::as_object) else {
        return Some("hiányoznak a forrás (könyv) adatai.");
    };
    let enum_ok = |key: &str, allowed: &[&str]| match src.get(key) {
        None | Some(Value::Null) => true,
        Some(v) => v.as_str().is_some_and(|s| allowed.contains(&s)),
    };
    if !src
        .get("category")
        .and_then(Value::as_str)
        .is_some_and(|c| ["tankonyv", "feladatgyujtemeny", "erettsegi", "sajat", "egyeb"].contains(&c))
    {
        return Some("hiányzik vagy ismeretlen a forrás kategóriája.");
    }
    if !enum_ok("kind", &["textbook", "erettsegi", "own", "worksheet"]) {
        return Some("ismeretlen forrástípus (tankönyv, érettségi, saját vagy feladatlap lehet).");
    }
    if !enum_ok("exam_session", &["majus", "oktober", "februar"]) {
        return Some("az érettségi időszaka csak május, október vagy február lehet.");
    }
    if !enum_ok("exam_level", &["kozep", "emelt"]) {
        return Some("az érettségi szintje csak közép- vagy emelt szint lehet.");
    }
    if !enum_ok("exam_variant", &["fo", "id", "potlo", "minta"]) {
        return Some(
            "az érettségi feladatsor fajtája ismeretlen (fő, idegen nyelvű, pótló vagy minta lehet).",
        );
    }
    match src.get("exam_year") {
        None | Some(Value::Null) => {}
        Some(v) if v.as_u64().is_some_and(|y| (1990..=2100).contains(&y)) => {}
        Some(_) => return Some("az érettségi éve csak 1990 és 2100 közötti évszám lehet."),
    }
    match src.get("grade_hint") {
        None | Some(Value::Null) => {}
        Some(v) if v.as_u64().is_some_and(|g| (9..=12).contains(&g)) => {}
        Some(_) => return Some("a forrás évfolyama csak 9–12 lehet."),
    }
    None
}

/// Imports a `*.hahnpack.zip` archive (one transaction) with the default options.
pub fn import_pack_zip(
    store: &mut Store,
    zip_path: &Path,
    assets: &AssetTarget,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<ImportSummary> {
    import_pack_zip_with(store, zip_path, assets, ImportOptions::default(), progress)
}

/// Dry run of a `*.hahnpack.zip`: counts what an import with the default policy would do; writes nothing.
pub fn preview_pack_zip(store: &mut Store, zip_path: &Path) -> Result<PackPreview> {
    let (manifest, _, _) = open_pack(zip_path)?;
    let source_is_new = !source_exists(&store.conn, &manifest.source.id)?;
    // assets are never written in a dry run; the target only shapes relative paths
    let target = AssetTarget::packs(Path::new(""));
    let options = ImportOptions {
        on_duplicate: DuplicatePolicy::Skip,
        dry_run: true,
    };
    let s = import_pack_zip_with(store, zip_path, &target, options, &mut |_| {})?;
    let count = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    let duplicate_count = s.updated + count(s.skipped_duplicates.len()) + count(s.kept_local.len());
    Ok(PackPreview {
        pack_id: manifest.pack_id.clone(),
        source_id: manifest.source.id.clone(),
        source_title: manifest.source.title.clone(),
        source_is_new,
        problem_count: s.inserted + duplicate_count + count(s.invalid.len()),
        new_count: s.inserted,
        duplicate_count,
        update_count: s.updated,
        kept_local_count: count(s.kept_local.len()),
        invalid: s.invalid,
        warnings: s.warnings,
    })
}

fn source_exists(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

type OpenedPack = (PackManifest, String, zip::ZipArchive<std::fs::File>);

fn open_pack(zip_path: &Path) -> Result<OpenedPack> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| PackError::Unreadable)?;
    let manifest_text =
        read_entry(&mut archive, "manifest.json", MAX_MANIFEST_BYTES)?.ok_or(PackError::MissingEntry {
            name: "manifest.json".into(),
        })?;
    let lines =
        read_entry(&mut archive, "problems.jsonl", MAX_LINES_BYTES)?.ok_or(PackError::MissingEntry {
            name: "problems.jsonl".into(),
        })?;
    let manifest_text = String::from_utf8(manifest_text).map_err(|_| PackError::InvalidManifest {
        reason_hu: "az adatlap nem értelmezhető.".into(),
    })?;
    let lines = String::from_utf8(lines).map_err(|_| PackError::Unreadable)?;
    let manifest = parse_manifest(&manifest_text)?;
    Ok((manifest, lines, archive))
}

/// Imports a `*.hahnpack.zip` archive (one transaction) with explicit options.
pub fn import_pack_zip_with(
    store: &mut Store,
    zip_path: &Path,
    assets: &AssetTarget,
    options: ImportOptions,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<ImportSummary> {
    let (manifest, lines, mut archive) = open_pack(zip_path)?;
    let mut reader = |path: &str| -> std::io::Result<Option<Vec<u8>>> {
        read_entry(&mut archive, path, MAX_ASSET_BYTES).map_err(|_| std::io::Error::other("asset"))
    };
    import_pack_with(store, &manifest, &lines, &mut reader, assets, options, progress)
}

fn read_entry(
    archive: &mut zip::ZipArchive<std::fs::File>,
    name: &str,
    max: u64,
) -> std::result::Result<Option<Vec<u8>>, PackError> {
    let mut entry = match archive.by_name(name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(PackError::Unreadable),
    };
    if entry.size() > max {
        return Err(PackError::Unreadable);
    }
    let mut buf = Vec::new();
    entry
        .by_ref()
        .take(max + 1)
        .read_to_end(&mut buf)
        .map_err(|_| PackError::Unreadable)?;
    if buf.len() as u64 > max {
        return Err(PackError::Unreadable);
    }
    Ok(Some(buf))
}

/// Imports an already-opened pack with the default options (see [`import_pack_with`]).
pub fn import_pack(
    store: &mut Store,
    manifest: &PackManifest,
    lines: &str,
    asset_reader: &mut AssetReader<'_>,
    assets: &AssetTarget,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<ImportSummary> {
    import_pack_with(
        store,
        manifest,
        lines,
        asset_reader,
        assets,
        ImportOptions::default(),
        progress,
    )
}

/// Imports an already-opened pack: `lines` is the `problems.jsonl` text, `asset_reader` returns pack files by
/// path. The whole pack runs in one transaction; invalid lines are reported and skipped, fatal errors roll back.
/// With `options.dry_run` the transaction is rolled back and no asset file is written.
pub fn import_pack_with(
    store: &mut Store,
    manifest: &PackManifest,
    lines: &str,
    asset_reader: &mut AssetReader<'_>,
    assets: &AssetTarget,
    options: ImportOptions,
    progress: &mut dyn FnMut(ImportProgress),
) -> Result<ImportSummary> {
    let mut summary = ImportSummary::default();
    let source = manifest_source(manifest, &mut summary.warnings)?;
    summary.source_id = source.id.clone();

    let lines = lines.trim_start_matches('\u{feff}');
    let all: Vec<&str> = lines.lines().collect();
    let total = u32::try_from(all.iter().filter(|l| !l.trim().is_empty()).count()).unwrap_or(u32::MAX);
    if let Some(expected) = manifest.problem_count
        && expected != total
    {
        summary.warnings.push((
            0,
            format!("Az adatlap szerint {expected} feladat van a csomagban, de {total} feladatot találtunk."),
        ));
    }

    let tx = store.conn.transaction()?;
    upsert_source(&tx, &source)?;
    if let Some(notes) = manifest
        .source
        .grading_notes_md
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        crate::sources::set_grading_notes(&tx, &source.id, Some(&hm_math_core::normalize_text(notes).0))?;
    }
    let mut ctx = LineCtx {
        conn: &tx,
        source_id: &source.id,
        reader: asset_reader,
        assets,
        options,
        seen_external: HashMap::new(),
    };
    let mut done = 0u32;
    for (idx, line) in all.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let line_no = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        match ctx.process(line, line_no)? {
            Ok(outcome) => {
                for w in outcome.warnings {
                    summary.warnings.push((line_no, w));
                }
                match outcome.kind {
                    Outcome::Inserted => summary.inserted += 1,
                    Outcome::Updated => summary.updated += 1,
                    Outcome::Duplicate(id) => summary.skipped_duplicates.push((line_no, id)),
                    Outcome::KeptLocal(id) => summary.kept_local.push((line_no, id)),
                }
            }
            Err(reason) => summary.invalid.push((line_no, reason)),
        }
        done += 1;
        if done.is_multiple_of(PROGRESS_EVERY) {
            progress(ImportProgress { done, total });
        }
    }
    if options.dry_run {
        tx.rollback()?;
    } else {
        tx.commit()?;
    }
    progress(ImportProgress { done, total });
    summary.summary_hu = summary_sentence(&summary);
    Ok(summary)
}

fn manifest_source(m: &PackManifest, warnings: &mut Vec<(u32, String)>) -> Result<Source> {
    let s = &m.source;
    let kind = s.kind.unwrap_or_else(|| s.category.default_kind());
    let mut source = Source {
        id: s.id.clone(),
        title: s.title.clone(),
        short_label: s.short_label.clone(),
        category: s.category,
        kind,
        authors: s.authors.clone(),
        grade_hint: s.grade_hint,
        edition_year: s.edition_year.clone(),
        isbn: s.isbn.clone(),
        exam_year: s.exam_year,
        exam_session: s.exam_session,
        exam_level: s.exam_level,
        exam_variant: s.exam_variant,
        exam_date: s.exam_date.clone(),
        exam_variant_no: s.exam_variant_no,
        problem_count: 0,
    };
    if kind != SourceKind::Erettsegi
        && (source.exam_year.is_some()
            || source.exam_session.is_some()
            || source.exam_level.is_some()
            || source.exam_variant.is_some()
            || source.exam_date.is_some()
            || source.exam_variant_no.is_some())
    {
        source.exam_year = None;
        source.exam_session = None;
        source.exam_level = None;
        source.exam_variant = None;
        source.exam_date = None;
        source.exam_variant_no = None;
        warnings.push((
            0,
            "A vizsgaadatokat (év, időszak, szint) figyelmen kívül hagytuk, mert a forrás nem érettségi feladatsor."
                .into(),
        ));
    }
    validate_source(&source).map_err(|e| {
        let reason_hu = match &e {
            StoreError::InvalidInput { field } => match field.as_str() {
                "id" => "a forrás azonosítója érvénytelen.",
                "title" => "hiányzik a forrás címe.",
                "short_label" => "a forrás rövid neve hiányzik vagy 24 karakternél hosszabb.",
                "grade_hint" => "a forrás évfolyama csak 9–12 lehet.",
                "exam_year" => "az érettségi éve érvénytelen.",
                _ => "a forrás adatai hibásak.",
            },
            _ => "a forrás adatai hibásak.",
        };
        StoreError::Pack(PackError::InvalidManifest {
            reason_hu: reason_hu.into(),
        })
    })?;
    Ok(source)
}

// ------------------------------------------------------------------ per line

enum Outcome {
    Inserted,
    Updated,
    Duplicate(i32),
    KeptLocal(i32),
}

struct LineResult {
    kind: Outcome,
    warnings: Vec<String>,
}

struct PendingAsset {
    sha: String,
    rel_path: String,
    bytes: Vec<u8>,
    mime: &'static str,
    kind: &'static str,
    size: Option<(u32, u32)>,
}

struct BuiltFigures {
    figures: Vec<Figure>,
    pending: Vec<PendingAsset>,
    path_to_id: HashMap<String, String>,
    statement: Option<String>,
    solution: Option<String>,
    guide: Option<ScoringGuide>,
}

struct LineCtx<'a, 'r> {
    conn: &'a Connection,
    source_id: &'a str,
    reader: &'a mut AssetReader<'r>,
    assets: &'a AssetTarget,
    options: ImportOptions,
    seen_external: HashMap<String, u32>,
}

type LineOutcome = std::result::Result<LineResult, String>;

impl LineCtx<'_, '_> {
    /// Outer `Err` = fatal (rolls back the pack); inner `Err` = invalid line with a Hungarian reason.
    fn process(&mut self, line: &str, line_no: u32) -> Result<LineOutcome> {
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Ok(Err("A sor nem értelmezhető feladatleírásként.".into())),
        };
        let p = match validate_line(&value) {
            Ok(p) => p,
            Err(reason) => return Ok(Err(reason)),
        };
        let ext = p.external_id.trim().to_string();
        if let Some(first) = self.seen_external.get(&ext) {
            return Ok(Err(format!(
                "Ez a feladatazonosító már szerepelt a csomagban ({first}. sor)."
            )));
        }
        self.seen_external.insert(ext.clone(), line_no);

        let BuiltFigures {
            figures,
            pending,
            path_to_id,
            statement,
            solution,
            guide,
        } = match self.build_figures(&p)? {
            Ok(v) => v,
            Err(reason) => return Ok(Err(reason)),
        };

        let mut warnings = Vec::new();
        let content_doc = match (&statement, &p.statement_doc) {
            (Some(md), _) => {
                let d = hm_math_core::doc::from_markdown_math(md);
                warnings.extend(d.warnings.into_iter().map(|w| w.message_hu));
                d.doc
            }
            (None, Some(doc)) => rewrite_asset_refs(doc, &path_to_id),
            (None, None) => return Ok(Err("Hiányzik a feladat szövege.".into())),
        };
        let solution_doc = match (&solution, &p.solution_doc) {
            (Some(md), _) if !md.trim().is_empty() => {
                let d = hm_math_core::doc::from_markdown_math(md);
                warnings.extend(d.warnings.into_iter().map(|w| w.message_hu));
                Some(d.doc)
            }
            (_, Some(doc)) => Some(rewrite_asset_refs(doc, &path_to_id)),
            _ => None,
        };
        let input = ProblemInput {
            id: None,
            evfolyam: p.evfolyam,
            szint: p.szint,
            temakor_fo: p.temakor_fo,
            temakor_al: p.temakor_al.clone(),
            nehezseg: p.nehezseg,
            tipus: p.tipus,
            source_id: Some(self.source_id.to_string()),
            source_ref: p.source_ref.clone(),
            chapter_hint: p.chapter_hint.clone(),
            ajanlott_pontszam: p.ajanlott_pontszam,
            exam_part: p.exam_part,
            exam_number: p.exam_number,
            official_points: p.official_points,
            exam_paper: None,
            cimkek: p.cimkek.clone(),
            content_doc,
            solution_doc,
            diagrams: figures,
            scoring_guide: guide,
            solution_origin: p.solution_origin,
            topic_ids: None,
            topic_path: (!p.topic_path.is_empty()).then(|| p.topic_path.clone()),
        };
        let prepared = match prepare(self.conn, &input) {
            Ok(v) => v,
            Err(StoreError::InvalidInput { field }) => return Ok(Err(field_reason(&field))),
            Err(e) => return Err(e),
        };
        warnings.extend(prepared.warnings_hu.iter().cloned());
        let hash = prepared.content_hash.clone();

        let existing: Option<(i32, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT id, content_hash, origin_hash FROM problems WHERE source_id = ?1 AND external_id = ?2",
                params![self.source_id, ext],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let policy = self.options.on_duplicate;
        let kind = match existing {
            Some((id, current, _)) if current == hash => Outcome::Duplicate(id),
            Some((id, current, origin))
                if policy == DuplicatePolicy::Update
                    || (policy == DuplicatePolicy::Skip && origin.as_deref() == Some(current.as_str())) =>
            {
                self.persist_assets(&pending)?;
                update_prepared(self.conn, id, &prepared, Some(&hash))?;
                Outcome::Updated
            }
            Some((id, _, _)) if policy == DuplicatePolicy::Skip => Outcome::KeptLocal(id),
            Some(_) => match find_by_hash(self.conn, &hash, None)? {
                // KeepBoth: the pack's version may already be in the bank as an earlier copy
                Some(id) => Outcome::Duplicate(id),
                None => {
                    let copy_ext = self.fresh_external_id(&ext)?;
                    self.persist_assets(&pending)?;
                    insert_prepared(self.conn, &prepared, Some(&copy_ext), Some(&hash))?;
                    warnings.push(format!(
                        "A bankban lévő változat mellé új példányként mentettük ({copy_ext})."
                    ));
                    Outcome::Inserted
                }
            },
            None => match find_by_hash(self.conn, &hash, None)? {
                // The bank holds a poorer copy (the teacher's retyped version of an official problem): the pack's
                // fuller version is inserted and the copy merged into it, reversibly (ADR-024 §5).
                Some(id)
                    if policy != DuplicatePolicy::KeepBoth
                        && crate::dedup::prepared_is_fuller(self.conn, &prepared, id)? =>
                {
                    self.persist_assets(&pending)?;
                    let new_id = insert_prepared(self.conn, &prepared, Some(&ext), Some(&hash))?;
                    crate::dedup::merge_in(
                        self.conn,
                        &crate::dedup::MergeRequest {
                            canonical_id: new_id,
                            merged_id: id,
                            absorb_tags: true,
                            absorb_chapter_hint: true,
                            absorb_figures: true,
                            subset_part: None,
                        },
                    )?;
                    warnings.push(format!(
                        "A bankban már megvolt ennek a feladatnak egy hiányosabb változata (#{id}). \
                         Összevontuk őket: ez a teljesebb változat maradt meg."
                    ));
                    Outcome::Inserted
                }
                Some(id) if policy != DuplicatePolicy::KeepBoth => Outcome::Duplicate(id),
                _ => {
                    self.persist_assets(&pending)?;
                    insert_prepared(self.conn, &prepared, Some(&ext), Some(&hash))?;
                    Outcome::Inserted
                }
            },
        };
        Ok(Ok(LineResult { kind, warnings }))
    }

    /// Builds the figure list and rewrites Markdown figure references. Returns the figures, the assets to persist
    /// and the (possibly rewritten) statement / solution Markdown.
    fn build_figures(&mut self, p: &PackProblem) -> Result<std::result::Result<BuiltFigures, String>> {
        let mut figures = Vec::new();
        let mut ids: HashSet<String> = HashSet::new();
        for d in &p.diagrams {
            if !is_figure_id(&d.id) || !ids.insert(d.id.clone()) {
                return Ok(Err("Az egyik paraméteres ábra azonosítója érvénytelen.".into()));
            }
            let Ok(spec) = serde_json::from_value::<hm_diagrams::DiagramSpec>(d.spec.clone()) else {
                return Ok(Err(format!("A(z) „{}” paraméteres ábra leírása hibás.", d.id)));
            };
            if d.width_mm.is_some_and(|w| !(10.0..=170.0).contains(&w)) {
                return Ok(Err("Egy ábra szélessége csak 10 és 170 mm között lehet.".into()));
            }
            figures.push(Figure::Parametric {
                id: d.id.clone(),
                spec,
                width_mm: d.width_mm,
            });
        }

        // Asset refs: listed ones plus any `![alt](assets/…)` found in the Markdown.
        let mut statement = p.statement_markdown_math.clone();
        let mut solution = p.solution_markdown_math.clone();
        let mut guide = p.scoring_guide.clone();
        let guide_md: Vec<String> = guide
            .as_ref()
            .map(|g| g.md_strings().into_iter().map(str::to_string).collect())
            .unwrap_or_default();
        // path, alt, solution role, print width
        let mut refs: Vec<(String, Option<String>, bool, Option<f64>)> = Vec::new();
        for a in &p.assets {
            if !refs.iter().any(|(path, ..)| *path == a.path) {
                refs.push((
                    a.path.clone(),
                    a.alt_hu.clone(),
                    a.role.as_deref() == Some("solution_figure"),
                    a.width_mm.filter(|w| w.is_finite() && (10.0..=170.0).contains(w)),
                ));
            }
        }
        let guide_joined = (!guide_md.is_empty()).then(|| guide_md.join("\n\n"));
        for (md, is_solution) in [(&statement, false), (&solution, true), (&guide_joined, true)] {
            for r in md.as_deref().map(image_refs).unwrap_or_default() {
                if r.url.starts_with("assets/") && !refs.iter().any(|(path, ..)| *path == r.url) {
                    // A `felirat:` alt is the figure's caption (ADR-028): its text, not the marker, describes it.
                    let alt_text = hm_math_core::doc::caption_text(&r.alt)
                        .unwrap_or(&r.alt)
                        .to_string();
                    let alt = (!alt_text.trim().is_empty()).then_some(alt_text);
                    refs.push((r.url.clone(), alt, is_solution, None));
                }
            }
        }

        let mut pending = Vec::new();
        let mut path_to_id: HashMap<String, String> = HashMap::new();
        for (path, alt, is_solution, width_mm) in &refs {
            let Some(ext) = asset_ext(path) else {
                return Ok(Err(format!("Nem támogatott ábrafájl: {path}")));
            };
            let bytes = match (self.reader)(path) {
                Ok(Some(b)) => b,
                Ok(None) => return Ok(Err(format!("Hiányzó ábrafájl: {path}"))),
                Err(_) => return Ok(Err(format!("Az ábrafájl nem olvasható: {path}"))),
            };
            if !magic_ok(ext, &bytes) {
                return Ok(Err(format!("Az ábrafájl sérült: {path}")));
            }
            let sha = sha256_hex(&bytes);
            let existing: Option<String> = self
                .conn
                .query_row("SELECT rel_path FROM assets WHERE sha256 = ?1", [&sha], |r| {
                    r.get(0)
                })
                .optional()?;
            let rel_path =
                existing.unwrap_or_else(|| format!("{}/{sha}.{ext}", self.assets.subdir.trim_matches('/')));
            let id = unique_id(&figure_id_from_path(path), &mut ids);
            path_to_id.insert(path.clone(), id.clone());
            let (mime, kind) = match ext {
                "png" => ("image/png", "figure"),
                "svg" => ("image/svg+xml", "diagram_svg"),
                _ => ("image/jpeg", "figure"),
            };
            figures.push(Figure::Asset {
                id: id.clone(),
                path: rel_path.clone(),
                mime: mime.into(),
                alt_hu: alt.clone(),
                width_mm: *width_mm,
            });
            let size = (ext == "png").then(|| png_size(&bytes)).flatten();
            pending.push(PendingAsset {
                sha,
                rel_path,
                bytes,
                mime,
                kind,
                size,
            });
            // Rewrite references; append the figure when the text does not reference it at all.
            let referenced = [&statement, &solution, &guide_joined].iter().any(|md| {
                md.as_deref()
                    .is_some_and(|m| image_refs(m).iter().any(|r| r.url == *path))
            });
            for md in [&mut statement, &mut solution] {
                if let Some(text) = md.as_mut() {
                    *text = rewrite_url(text, path, &format!("asset:{id}"));
                }
            }
            if let Some(g) = guide.as_mut() {
                g.for_each_md_mut(|text| *text = rewrite_url(text, path, &format!("asset:{id}")));
            }
            if !referenced && p.statement_doc.is_none() {
                let alt_text = alt.clone().unwrap_or_else(|| "ábra".into());
                let target = if *is_solution && solution.is_some() {
                    &mut solution
                } else {
                    &mut statement
                };
                if let Some(text) = target.as_mut() {
                    text.push_str(&format!("\n\n![{alt_text}](asset:{id})"));
                }
            }
        }

        // Parametric diagrams nowhere referenced are appended to the statement.
        if p.statement_doc.is_none() {
            for f in &figures {
                if let Figure::Parametric { id, .. } = f {
                    let url = format!("diagram:{id}");
                    let referenced = [&statement, &solution].iter().any(|md| {
                        md.as_deref()
                            .is_some_and(|m| image_refs(m).iter().any(|r| r.url == url))
                    });
                    if !referenced && let Some(text) = statement.as_mut() {
                        text.push_str(&format!("\n\n![ábra]({url})"));
                    }
                }
            }
        }
        Ok(Ok(BuiltFigures {
            figures,
            pending,
            path_to_id,
            statement,
            solution,
            guide,
        }))
    }

    /// `ext~2`, `ext~3` … — the first external id not yet used in this source.
    fn fresh_external_id(&self, ext: &str) -> Result<String> {
        for n in 2..10_000u32 {
            let candidate = format!("{ext}~{n}");
            let taken: Option<i32> = self
                .conn
                .query_row(
                    "SELECT id FROM problems WHERE source_id = ?1 AND external_id = ?2",
                    params![self.source_id, candidate],
                    |r| r.get(0),
                )
                .optional()?;
            if taken.is_none() {
                return Ok(candidate);
            }
        }
        Err(StoreError::invalid("external_id"))
    }

    /// Copies assets into the asset directory (content-addressed) and registers them. Dry runs write no files.
    fn persist_assets(&self, pending: &[PendingAsset]) -> Result<()> {
        for a in pending {
            let dest = self.assets.root.join(&a.rel_path);
            if !self.options.dry_run && !dest.exists() {
                if let Some(dir) = dest.parent() {
                    std::fs::create_dir_all(dir).map_err(|_| PackError::AssetWrite)?;
                }
                let tmp = dest.with_extension("part");
                std::fs::write(&tmp, &a.bytes).map_err(|_| PackError::AssetWrite)?;
                std::fs::rename(&tmp, &dest).map_err(|_| PackError::AssetWrite)?;
            }
            self.conn.execute(
                "INSERT INTO assets (sha256, rel_path, mime, kind, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(sha256) DO NOTHING",
                params![
                    a.sha,
                    a.rel_path,
                    a.mime,
                    a.kind,
                    a.size.map(|s| s.0),
                    a.size.map(|s| s.1)
                ],
            )?;
        }
        Ok(())
    }
}

fn field_reason(field: &str) -> String {
    match field {
        "evfolyam" => "Az évfolyam csak 9–12 lehet.",
        "nehezseg" => "A nehézség csak 1–5 lehet.",
        "exam_number" => "A vizsgafeladat sorszáma csak 1–30 lehet.",
        "content_doc" => "A feladat szövege hibás formátumú.",
        "solution_doc" => "A megoldás szövege hibás formátumú.",
        "cimkek" => "Az egyik címke üres vagy túl hosszú (legfeljebb 60 karakter).",
        "diagrams" => "Az ábrák azonosítói ismétlődnek.",
        _ => "A feladat egyik adata hibás.",
    }
    .into()
}

fn validate_line(v: &Value) -> std::result::Result<PackProblem, String> {
    let Some(obj) = v.as_object() else {
        return Err("A sor nem feladatleírást tartalmaz.".into());
    };
    let str_field = |k: &str| obj.get(k).and_then(Value::as_str);
    let ext_ok = str_field("external_id")
        .map(str::trim)
        .is_some_and(|s| !s.is_empty() && s.chars().count() <= 120);
    if !ext_ok {
        return Err("Hiányzik vagy érvénytelen a feladat azonosítója.".into());
    }
    if !obj
        .get("evfolyam")
        .and_then(Value::as_u64)
        .is_some_and(|g| (9..=12).contains(&g))
    {
        return Err("Az évfolyam csak 9–12 lehet.".into());
    }
    if !matches!(str_field("szint"), Some("kozepszint" | "emelt")) {
        return Err("A szint csak középszint vagy emelt lehet.".into());
    }
    if !str_field("temakor_fo").is_some_and(|t| TemakorFo::ALL.iter().any(|b| b.code() == t)) {
        return Err("Ismeretlen főtémakör.".into());
    }
    if !obj
        .get("nehezseg")
        .and_then(Value::as_u64)
        .is_some_and(|n| (1..=5).contains(&n))
    {
        return Err("A nehézség csak 1–5 lehet.".into());
    }
    if !matches!(str_field("tipus"), Some("gyakorlo" | "temazaro" | "beugro")) {
        return Err("Ismeretlen feladattípus (gyakorló, témazáró vagy beugró lehet).".into());
    }
    let has_md = str_field("statement_markdown_math").is_some_and(|s| !s.trim().is_empty());
    let has_doc = obj.get("statement_doc").is_some_and(Value::is_object);
    match (has_md, has_doc) {
        (true, true) => return Err("A feladat szövege kétféle formában is meg van adva.".into()),
        (false, false) => return Err("Hiányzik a feladat szövege.".into()),
        _ => {}
    }
    if let Some(n) = obj.get("exam_number").filter(|v| !v.is_null())
        && !n.as_u64().is_some_and(|n| (1..=30).contains(&n))
    {
        return Err("A vizsgafeladat sorszáma csak 1–30 lehet.".into());
    }
    if let Some(part) = obj.get("exam_part").filter(|v| !v.is_null())
        && !matches!(part.as_str(), Some("I." | "II." | "II/A." | "II/B."))
    {
        return Err("Ismeretlen vizsgarész (I., II., II/A. vagy II/B. lehet).".into());
    }
    if let Some(p) = obj.get("official_points").filter(|v| !v.is_null())
        && p.as_u64().is_none()
    {
        return Err("A hivatalos pontszám csak nemnegatív egész szám lehet.".into());
    }
    if let Some(p) = obj.get("ajanlott_pontszam").filter(|v| !v.is_null())
        && p.as_u64().is_none()
    {
        return Err("Az ajánlott pontszám csak nemnegatív egész szám lehet.".into());
    }
    if let Some(assets) = obj.get("assets").and_then(Value::as_array) {
        for a in assets {
            let path = a.get("path").and_then(Value::as_str).unwrap_or_default();
            if asset_ext(path).is_none() {
                return Err(format!("Érvénytelen ábrafájl-hivatkozás: {path}"));
            }
            if let Some(role) = a.get("role").filter(|v| !v.is_null())
                && !matches!(role.as_str(), Some("figure" | "solution_figure"))
            {
                return Err("Egy ábra szerepe csak „figure” vagy „solution_figure” lehet.".into());
            }
        }
    }
    serde_json::from_value(v.clone()).map_err(|_| "A feladat egyik adata hibás formátumú.".to_string())
}

// ------------------------------------------------------------------ helpers

/// `^assets/[^/\\]+\.(png|svg|jpg|jpeg)$` → normalized extension.
fn asset_ext(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix("assets/")?;
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        return None;
    }
    let (_, ext) = name.rsplit_once('.')?;
    match ext.to_ascii_lowercase().as_str() {
        "png" => Some("png"),
        "svg" => Some("svg"),
        "jpg" | "jpeg" => Some("jpg"),
        _ => None,
    }
}

fn magic_ok(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "svg" => {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
            head.contains("<svg")
        }
        _ => false,
    }
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let w = bytes.get(16..20)?;
    let h = bytes.get(20..24)?;
    Some((
        u32::from_be_bytes([w[0], w[1], w[2], w[3]]),
        u32::from_be_bytes([h[0], h[1], h[2], h[3]]),
    ))
}

/// `^[a-z0-9_-]{1,40}$`
fn is_figure_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn figure_id_from_path(path: &str) -> String {
    let stem = path
        .rsplit('/')
        .next()
        .and_then(|n| n.rsplit_once('.').map(|(s, _)| s))
        .unwrap_or_default();
    let id: String = stem
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .take(36)
        .collect();
    if id.is_empty() { "kep".into() } else { id }
}

fn unique_id(base: &str, ids: &mut HashSet<String>) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while !ids.insert(candidate.clone()) {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

struct ImageRef {
    alt: String,
    url: String,
}

/// `![alt](url)` occurrences in Markdown-math text.
fn image_refs(md: &str) -> Vec<ImageRef> {
    let mut out = Vec::new();
    let mut rest = md;
    while let Some(start) = rest.find("![") {
        let after = &rest[start + 2..];
        let Some(mid) = after.find("](") else { break };
        let alt = &after[..mid];
        let tail = &after[mid + 2..];
        let Some(end) = tail.find(')') else { break };
        if !alt.contains('\n') {
            out.push(ImageRef {
                alt: alt.to_string(),
                url: tail[..end].trim().to_string(),
            });
        }
        rest = &tail[end..];
    }
    out
}

fn rewrite_url(md: &str, from: &str, to: &str) -> String {
    md.replace(&format!("]({from})"), &format!("]({to})"))
}

/// In a Tiptap document, figure nodes may reference pack assets by path; point them to the figure id instead.
fn rewrite_asset_refs(doc: &Value, path_to_id: &HashMap<String, String>) -> Value {
    fn walk(v: &mut Value, path_to_id: &HashMap<String, String>) {
        match v {
            Value::Object(map) => {
                if matches!(
                    map.get("type").and_then(Value::as_str),
                    Some("figure" | "figureRowItem")
                ) && let Some(attrs) = map.get_mut("attrs").and_then(Value::as_object_mut)
                {
                    let new_ref = attrs
                        .get("ref")
                        .and_then(Value::as_str)
                        .and_then(|r| path_to_id.get(r))
                        .cloned();
                    if let Some(id) = new_ref {
                        attrs.insert("ref".into(), Value::String(id));
                    }
                }
                for child in map.values_mut() {
                    walk(child, path_to_id);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|i| walk(i, path_to_id)),
            _ => {}
        }
    }
    let mut doc = doc.clone();
    walk(&mut doc, path_to_id);
    doc
}

/// Hungarian thousands grouping for numbers ≥ 10 000 (`12 345`, non-breaking space).
fn fmt_count(n: usize) -> String {
    let s = n.to_string();
    if n < 10_000 {
        return s;
    }
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(ch);
    }
    out
}

/// "632 új feladat betöltve (8 már szerepelt a bankban)".
pub fn summary_sentence(s: &ImportSummary) -> String {
    let mut extras = Vec::new();
    if !s.skipped_duplicates.is_empty() {
        extras.push(format!(
            "{} már szerepelt a bankban",
            fmt_count(s.skipped_duplicates.len())
        ));
    }
    if s.updated > 0 {
        extras.push(format!("{} frissítve", fmt_count(s.updated as usize)));
    }
    if !s.kept_local.is_empty() {
        extras.push(format!(
            "{} helyben módosított feladat változatlanul maradt",
            fmt_count(s.kept_local.len())
        ));
    }
    if !s.invalid.is_empty() {
        extras.push(format!("{} hibás sor kimaradt", fmt_count(s.invalid.len())));
    }
    let head = if s.inserted == 0 {
        "Nincs új feladat a csomagban".to_string()
    } else {
        format!("{} új feladat betöltve", fmt_count(s.inserted as usize))
    };
    if extras.is_empty() {
        head
    } else {
        format!("{head} ({})", extras.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_sentence_matches_spec_wording() {
        let s = ImportSummary {
            inserted: 632,
            skipped_duplicates: (0..8).map(|i| (i, 1)).collect(),
            ..Default::default()
        };
        assert_eq!(
            summary_sentence(&s),
            "632 új feladat betöltve (8 már szerepelt a bankban)"
        );
        let s = ImportSummary {
            inserted: 12_345,
            ..Default::default()
        };
        assert_eq!(summary_sentence(&s), "12\u{a0}345 új feladat betöltve");
    }

    #[test]
    fn asset_paths_are_validated() {
        assert_eq!(asset_ext("assets/p145_8.png"), Some("png"));
        assert_eq!(asset_ext("assets/a.JPEG"), Some("jpg"));
        assert_eq!(asset_ext("assets/../x.png"), None);
        assert_eq!(asset_ext("x.png"), None);
        assert_eq!(asset_ext("assets/x.gif"), None);
    }

    #[test]
    fn image_refs_are_found_and_rewritten() {
        let md = "Lásd az ábrát:\n\n![Kocka hálója](assets/kocka.png)\n\n![ábra](diagram:d1)";
        let refs = image_refs(md);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].url, "assets/kocka.png");
        assert_eq!(refs[1].alt, "ábra");
        assert!(rewrite_url(md, "assets/kocka.png", "asset:kocka").contains("](asset:kocka)"));
    }

    #[test]
    fn newer_schema_versions_are_rejected_in_hungarian() {
        let err = parse_manifest(r#"{"schema_version": 2}"#).unwrap_err();
        assert_eq!(
            err.message_hu(),
            "Ez a feladatcsomag egy újabb programverzióhoz készült."
        );
    }
}
