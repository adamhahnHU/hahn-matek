//! Duplicate detection and reversible merges (ADR-024 §3–5).
//!
//! - [`Store::find_duplicates`] checks a problem about to be saved (Word import staging, a manual check) against the
//!   bank; [`Store::problem_duplicates`] does the same for a stored problem and [`Store::find_all_duplicates`] for
//!   the whole bank (the "Duplikátumok keresése" action).
//! - Three signals: the **exam key** (same érettségi paper + problem number), the **content hash** and a **near
//!   match** (Jaccard ≥ 0.8 over 3-token shingles of the folded plain text, with an equal multiset of numbers; the
//!   candidates are the FTS top 50).
//! - [`fuller`] is the deterministic completeness order of ADR-024 §4; the first differing field is the reason.
//! - [`Store::merge_problems`] hides the poorer problem behind the fuller one (`merged_into`) and records what the
//!   canonical problem absorbed, so [`Store::split_merge`] can undo it exactly.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::model::{Figure, ProblemCard, ProblemInput, SolutionOrigin};
use crate::problems::{figures_col, load_tags, prepare, set_tags};
use crate::{Result, Store, StoreError};

/// Jaccard similarity (in percent) from which two statements are a near match.
pub const NEAR_MATCH_PERCENT: u8 = 80;
/// Shingle width in tokens.
const SHINGLE: usize = 3;
/// FTS candidates examined per problem.
const FTS_CANDIDATES: u32 = 50;
/// Distinctive words used to query FTS for candidates.
const FTS_TERMS: usize = 12;

/// Why two problems are thought to be the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DuplicateSignal {
    /// Same érettségi paper and problem number.
    ExamKey,
    /// Identical statement after normalization.
    ContentHash,
    /// Nearly identical statement with the same numbers.
    NearMatch,
}

/// The first field in which the fuller version wins (ADR-024 §4, in this order). Shown to the teacher as a reason,
/// never as a score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FullerReason {
    /// Has the official scoring guide.
    ScoringGuide,
    /// Its solution is the official one.
    OfficialSolution,
    /// Has a solution at all.
    HasSolution,
    /// Has more sub-parts.
    MoreSubParts,
    /// Has more editable figures.
    MoreParametricFigures,
    /// Has more figures.
    MoreFigures,
    /// Has official points.
    OfficialPoints,
    /// Longer statement.
    LongerStatement,
    /// Equally complete; the older problem is kept.
    Older,
}

/// A bank problem that duplicates the checked one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DuplicateMatch {
    pub problem_id: i32,
    /// Strongest first.
    pub signals: Vec<DuplicateSignal>,
    /// Statement similarity, 0–100.
    pub similarity: u8,
    /// The bank problem is the fuller one (it would stay canonical).
    pub existing_is_fuller: bool,
    pub reason: FullerReason,
    /// Exam key and content hash both match: safe to merge without asking (ADR-024 §5).
    pub automatic: bool,
}

/// Two bank problems that look like the same problem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DuplicatePair {
    /// The fuller problem, kept as canonical by a merge.
    pub keep_id: i32,
    pub other_id: i32,
    pub signals: Vec<DuplicateSignal>,
    pub similarity: u8,
    pub reason: FullerReason,
    pub automatic: bool,
}

/// What a merge of `other_id` into `keep_id` would carry over (each can be unticked).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MergePreview {
    pub keep_id: i32,
    pub other_id: i32,
    pub reason: FullerReason,
    /// Tags of the other problem the canonical one lacks.
    pub tags: Vec<String>,
    /// The other problem's chapter hint, when the canonical one has none.
    pub chapter_hint: Option<String>,
    /// Number of figures taken over (only when the canonical problem has none).
    pub figures: u32,
}

/// Merge `merged_id` into `canonical_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MergeRequest {
    pub canonical_id: i32,
    pub merged_id: i32,
    pub absorb_tags: bool,
    pub absorb_chapter_hint: bool,
    pub absorb_figures: bool,
    /// The merged problem is this sub-part (`c`) of the canonical one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub subset_part: Option<String>,
}

/// A problem merged into a canonical one ("Összevont változatok").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MergedVariant {
    pub card: ProblemCard,
    pub subset_part: Option<String>,
    pub merged_at: String,
}

/// What a merge added to the canonical problem (`problem_merges.absorbed_json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Absorbed {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    chapter_hint: Option<String>,
    #[serde(default)]
    figures: Vec<String>,
    /// Topic tree nodes added as secondary links (ADR-025).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    topics: Vec<i32>,
}

// ---------------------------------------------------------------------------------------------------------------
// Completeness

/// The fields of the completeness order, in order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Facts {
    /// `None` for a problem not saved yet (it counts as the newest).
    pub id: Option<i32>,
    pub scoring_guide: bool,
    pub official_solution: bool,
    pub has_solution: bool,
    pub sub_parts: usize,
    pub parametric_figures: usize,
    pub figures: usize,
    pub official_points: bool,
    pub text_len: usize,
}

impl Facts {
    #[allow(clippy::too_many_arguments)] // one argument per field of the order
    fn new(
        id: Option<i32>,
        guide: bool,
        origin: Option<SolutionOrigin>,
        solution: bool,
        content: &Value,
        figures: &[Figure],
        official_points: bool,
        plain: &str,
    ) -> Self {
        Self {
            id,
            scoring_guide: guide,
            official_solution: origin == Some(SolutionOrigin::Official),
            has_solution: solution,
            sub_parts: hm_math_core::doc::subpart_count(content),
            parametric_figures: figures
                .iter()
                .filter(|f| matches!(f, Figure::Parametric { .. }))
                .count(),
            figures: figures.len(),
            official_points,
            text_len: plain.chars().filter(|c| c.is_alphanumeric()).count(),
        }
    }
}

/// Which of the two is fuller (`Greater` = `a`), and the first field that decides it (ADR-024 §4).
pub(crate) fn fuller(a: &Facts, b: &Facts) -> (Ordering, FullerReason) {
    let steps: [(Ordering, FullerReason); 8] = [
        (a.scoring_guide.cmp(&b.scoring_guide), FullerReason::ScoringGuide),
        (
            a.official_solution.cmp(&b.official_solution),
            FullerReason::OfficialSolution,
        ),
        (a.has_solution.cmp(&b.has_solution), FullerReason::HasSolution),
        (a.sub_parts.cmp(&b.sub_parts), FullerReason::MoreSubParts),
        (
            a.parametric_figures.cmp(&b.parametric_figures),
            FullerReason::MoreParametricFigures,
        ),
        (a.figures.cmp(&b.figures), FullerReason::MoreFigures),
        (
            a.official_points.cmp(&b.official_points),
            FullerReason::OfficialPoints,
        ),
        (a.text_len.cmp(&b.text_len), FullerReason::LongerStatement),
    ];
    if let Some(step) = steps.into_iter().find(|(o, _)| o.is_ne()) {
        return step;
    }
    // Older wins; an unsaved problem is the newest.
    let older = match (a.id, b.id) {
        (Some(x), Some(y)) => y.cmp(&x),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => Ordering::Equal,
    };
    (older, FullerReason::Older)
}

// ---------------------------------------------------------------------------------------------------------------
// Near match

/// Folded words and numbers of a statement; `3,5`, `3.5` (and `3{,}5` rendered as plain text) are one token `3.5`.
pub(crate) fn tokens(plain: &str) -> Vec<String> {
    let chars: Vec<char> = hm_math_core::fold(plain).chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let joins_number = (c == ',' || c == '.')
            && i > 0
            && chars[i - 1].is_ascii_digit()
            && chars.get(i + 1).is_some_and(char::is_ascii_digit)
            && cur.chars().all(|d| d.is_ascii_digit() || d == '.');
        if c.is_alphanumeric() {
            cur.push(c);
        } else if joins_number && !cur.is_empty() {
            cur.push('.');
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_number(t: &str) -> bool {
    t.starts_with(|c: char| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The statement's fingerprint for near matching.
#[derive(Debug, Clone)]
pub(crate) struct Shape {
    shingles: HashSet<String>,
    numbers: BTreeMap<String, usize>,
    words: Vec<String>,
}

impl Shape {
    pub(crate) fn of(plain: &str) -> Self {
        let toks = tokens(plain);
        let shingles = if toks.len() < SHINGLE {
            std::iter::once(toks.join(" "))
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            toks.windows(SHINGLE).map(|w| w.join(" ")).collect()
        };
        let mut numbers = BTreeMap::new();
        for t in toks.iter().filter(|t| is_number(t)) {
            *numbers.entry(t.clone()).or_insert(0) += 1;
        }
        let mut words: Vec<String> = toks
            .iter()
            .filter(|t| !is_number(t) && t.chars().count() >= 4)
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
        words.truncate(FTS_TERMS);
        Self {
            shingles,
            numbers,
            words,
        }
    }

    /// Jaccard similarity in percent.
    pub(crate) fn similarity(&self, other: &Shape) -> u8 {
        let union = self.shingles.union(&other.shingles).count();
        if union == 0 {
            return 0;
        }
        let common = self.shingles.intersection(&other.shingles).count();
        u8::try_from(common * 100 / union).unwrap_or(100)
    }

    /// Near match: similar wording and exactly the same numbers (problems differing only in numbers are different).
    pub(crate) fn near(&self, other: &Shape) -> Option<u8> {
        let s = self.similarity(other);
        (s >= NEAR_MATCH_PERCENT && self.numbers == other.numbers).then_some(s)
    }

    fn fts_query(&self) -> Option<String> {
        (!self.words.is_empty()).then(|| {
            self.words
                .iter()
                .map(|w| format!("\"{w}\""))
                .collect::<Vec<_>>()
                .join(" OR ")
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Probing

/// The checked problem.
struct Probe {
    except: Option<i32>,
    exam: Option<(String, u32)>,
    hash: String,
    shape: Shape,
    facts: Facts,
}

/// A stored problem as seen by the checks.
struct Stored {
    facts: Facts,
    hash: String,
    plain: String,
}

const STORED_COLS: &str = "p.id, p.scoring_guide IS NOT NULL, p.solution_origin, p.solution_doc IS NOT NULL,
    p.content_doc, p.diagrams, p.official_points IS NOT NULL, p.plain_text, p.content_hash";

fn stored_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Stored> {
    let id: i32 = r.get(0)?;
    let origin: Option<SolutionOrigin> = crate::codes::opt_code(r, 2)?;
    let content = crate::codes::json_col(r, 4)?;
    let figures = figures_col(r, 5)?;
    let plain: String = r.get(7)?;
    Ok(Stored {
        facts: Facts::new(
            Some(id),
            r.get(1)?,
            origin,
            r.get(3)?,
            &content,
            &figures,
            r.get(6)?,
            &plain,
        ),
        hash: r.get(8)?,
        plain,
    })
}

fn load_stored(conn: &Connection, id: i32) -> Result<Stored> {
    conn.query_row(
        &format!("SELECT {STORED_COLS} FROM problems p WHERE p.id = ?1"),
        [id],
        stored_row,
    )
    .optional()
    .map_err(crate::map_row_err)?
    .ok_or(StoreError::NotFound)
}

/// The paper an érettségi-sourced problem belongs to: its cited paper, else its own source when that is a paper.
fn exam_key(
    conn: &Connection,
    exam_paper: Option<&str>,
    source_id: Option<&str>,
    number: Option<u32>,
) -> Result<Option<(String, u32)>> {
    let Some(number) = number else {
        return Ok(None);
    };
    if let Some(p) = exam_paper.map(str::trim).filter(|p| !p.is_empty()) {
        return Ok(Some((p.to_string(), number)));
    }
    let Some(src) = source_id.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let is_paper: bool = conn
        .query_row(
            "SELECT kind = 'erettsegi' FROM sources WHERE id = ?1",
            [src],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(false);
    Ok(is_paper.then(|| (src.to_string(), number)))
}

fn dismissed(conn: &Connection, a: i32, b: i32) -> Result<bool> {
    let (lo, hi) = (a.min(b), a.max(b));
    Ok(conn
        .query_row(
            "SELECT 1 FROM duplicate_dismissals WHERE a_id = ?1 AND b_id = ?2",
            [lo, hi],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn probe_matches(conn: &Connection, probe: &Probe) -> Result<Vec<DuplicateMatch>> {
    let except = probe.except.unwrap_or(-1);
    let mut signals: BTreeMap<i32, (BTreeSet<DuplicateSignal>, u8)> = BTreeMap::new();

    if let Some((paper, number)) = &probe.exam {
        let mut stmt = conn.prepare_cached(
            "SELECT p.id FROM problems p LEFT JOIN sources s ON s.id = p.source_id
             WHERE p.exam_number = ?2 AND p.merged_into IS NULL AND p.id <> ?3
               AND (p.exam_paper = ?1 OR (p.source_id = ?1 AND s.kind = 'erettsegi'))",
        )?;
        for id in stmt.query_map(params![paper, number, except], |r| r.get::<_, i32>(0))? {
            signals.entry(id?).or_default().0.insert(DuplicateSignal::ExamKey);
        }
    }
    {
        let mut stmt = conn.prepare_cached(
            "SELECT id FROM problems WHERE content_hash = ?1 AND merged_into IS NULL AND id <> ?2",
        )?;
        for id in stmt.query_map(params![probe.hash, except], |r| r.get::<_, i32>(0))? {
            let e = signals.entry(id?).or_default();
            e.0.insert(DuplicateSignal::ContentHash);
            e.1 = 100;
        }
    }
    if let Some(q) = probe.shape.fts_query() {
        let mut stmt = conn.prepare_cached(
            "SELECT p.id, p.plain_text FROM problems_fts f JOIN problems p ON p.id = f.rowid
             WHERE problems_fts MATCH ?1 AND p.merged_into IS NULL AND p.id <> ?2
             ORDER BY bm25(problems_fts) LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![q, except, FTS_CANDIDATES], |r| {
            Ok((r.get::<_, i32>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (id, plain) = row?;
            let shape = Shape::of(&plain);
            let sim = probe.shape.similarity(&shape);
            if let Some(s) = probe.shape.near(&shape)
                && signals
                    .get(&id)
                    .is_none_or(|e| !e.0.contains(&DuplicateSignal::ContentHash))
            {
                let e = signals.entry(id).or_default();
                e.0.insert(DuplicateSignal::NearMatch);
                e.1 = e.1.max(s);
            } else if let Some(e) = signals.get_mut(&id) {
                e.1 = e.1.max(sim);
            }
        }
    }

    let mut out = Vec::new();
    for (id, (sigs, mut similarity)) in signals {
        if let Some(own) = probe.except
            && dismissed(conn, own, id)?
        {
            continue;
        }
        let other = load_stored(conn, id)?;
        if similarity == 0 {
            similarity = probe.shape.similarity(&Shape::of(&other.plain));
        }
        let (ord, reason) = fuller(&other.facts, &probe.facts);
        let signals: Vec<DuplicateSignal> = sigs.into_iter().collect();
        let automatic =
            signals.contains(&DuplicateSignal::ExamKey) && signals.contains(&DuplicateSignal::ContentHash);
        out.push(DuplicateMatch {
            problem_id: id,
            signals,
            similarity,
            existing_is_fuller: ord.is_gt(),
            reason,
            automatic,
        });
    }
    out.sort_by(|a, b| {
        a.signals
            .cmp(&b.signals)
            .then(b.similarity.cmp(&a.similarity))
            .then(a.problem_id.cmp(&b.problem_id))
    });
    Ok(out)
}

fn stored_probe(conn: &Connection, id: i32) -> Result<Probe> {
    let s = load_stored(conn, id)?;
    let (paper, source, number): (Option<String>, Option<String>, Option<u32>) = conn.query_row(
        "SELECT exam_paper, source_id, exam_number FROM problems WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(Probe {
        except: Some(id),
        exam: exam_key(conn, paper.as_deref(), source.as_deref(), number)?,
        shape: Shape::of(&s.plain),
        hash: s.hash,
        facts: s.facts,
    })
}

fn is_merged(conn: &Connection, id: i32) -> Result<bool> {
    let m: Option<Option<i32>> = conn
        .query_row("SELECT merged_into FROM problems WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    match m {
        None => Err(StoreError::NotFound),
        Some(m) => Ok(m.is_some()),
    }
}

/// Appends a figure node for each id to the end of a Tiptap document.
fn with_figure_nodes(mut doc: Value, ids: &[String]) -> Value {
    if let Some(Value::Array(content)) = doc.get_mut("content") {
        for id in ids {
            content.push(serde_json::json!({ "type": "figure", "attrs": { "ref": id } }));
        }
    }
    doc
}

/// Removes the figure nodes referring to `ids`, wherever the editor has moved them since.
fn without_figure_nodes(mut doc: Value, ids: &[String]) -> Value {
    fn walk(v: &mut Value, ids: &[String]) {
        if let Some(Value::Array(content)) = v.get_mut("content") {
            content.retain(|n| {
                !(matches!(
                    n.get("type").and_then(Value::as_str),
                    Some("figure" | "figureRowItem")
                ) && n
                    .pointer("/attrs/ref")
                    .and_then(Value::as_str)
                    .is_some_and(|r| ids.iter().any(|i| i == r)))
            });
            for c in content {
                walk(c, ids);
            }
        }
    }
    walk(&mut doc, ids);
    doc
}

impl Store {
    /// Bank problems that duplicate `input` (its `id`, when set, is left out). Strongest signal first.
    pub fn find_duplicates(&self, input: &ProblemInput) -> Result<Vec<DuplicateMatch>> {
        let p = prepare(&self.conn, input)?;
        let content: Value = serde_json::from_str(&p.content_json).unwrap_or(Value::Null);
        let probe = Probe {
            except: input.id,
            exam: exam_key(
                &self.conn,
                input.exam_paper.as_deref(),
                input.source_id.as_deref(),
                input.exam_number,
            )?,
            hash: p.content_hash.clone(),
            shape: Shape::of(&p.plain_text),
            facts: Facts::new(
                input.id,
                p.guide_json.is_some(),
                input.solution_origin,
                p.solution_json.is_some(),
                &content,
                &input.diagrams,
                input.official_points.is_some(),
                &p.plain_text,
            ),
        };
        probe_matches(&self.conn, &probe)
    }

    /// Bank problems that duplicate a stored problem (merged problems and dismissed pairs are left out).
    pub fn problem_duplicates(&self, id: i32) -> Result<Vec<DuplicateMatch>> {
        if is_merged(&self.conn, id)? {
            return Ok(Vec::new());
        }
        probe_matches(&self.conn, &stored_probe(&self.conn, id)?)
    }

    /// Every duplicate pair in the bank, each once, strongest signal first.
    pub fn find_all_duplicates(&self) -> Result<Vec<DuplicatePair>> {
        let ids: Vec<i32> = self
            .conn
            .prepare("SELECT id FROM problems WHERE merged_into IS NULL ORDER BY id")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut pairs = Vec::new();
        // FTS candidates are not symmetric (a finds b does not imply b finds a): pairs are collected from both sides.
        let mut seen = HashSet::new();
        for id in ids {
            for m in probe_matches(&self.conn, &stored_probe(&self.conn, id)?)? {
                if !seen.insert((id.min(m.problem_id), id.max(m.problem_id))) {
                    continue;
                }
                let (keep_id, other_id) = if m.existing_is_fuller {
                    (m.problem_id, id)
                } else {
                    (id, m.problem_id)
                };
                pairs.push(DuplicatePair {
                    keep_id,
                    other_id,
                    signals: m.signals,
                    similarity: m.similarity,
                    reason: m.reason,
                    automatic: m.automatic,
                });
            }
        }
        pairs.sort_by(|a, b| {
            a.signals
                .cmp(&b.signals)
                .then(b.similarity.cmp(&a.similarity))
                .then(a.keep_id.min(a.other_id).cmp(&b.keep_id.min(b.other_id)))
        });
        Ok(pairs)
    }

    /// Which of two problems is fuller and what a merge would carry over.
    pub fn merge_preview(&self, a: i32, b: i32) -> Result<MergePreview> {
        if a == b {
            return Err(StoreError::invalid("merged_id"));
        }
        let (sa, sb) = (load_stored(&self.conn, a)?, load_stored(&self.conn, b)?);
        let (ord, reason) = fuller(&sa.facts, &sb.facts);
        let (keep_id, other_id) = if ord.is_lt() { (b, a) } else { (a, b) };
        let (keep, other) = (self.get_problem(keep_id)?, self.get_problem(other_id)?);
        let have: HashSet<String> = keep.cimkek.iter().map(|t| t.to_lowercase()).collect();
        Ok(MergePreview {
            keep_id,
            other_id,
            reason,
            tags: other
                .cimkek
                .into_iter()
                .filter(|t| !have.contains(&t.to_lowercase()))
                .collect(),
            chapter_hint: other.chapter_hint.filter(|_| keep.chapter_hint.is_none()),
            figures: if keep.diagrams.is_empty() {
                u32::try_from(other.diagrams.len()).unwrap_or(u32::MAX)
            } else {
                0
            },
        })
    }

    /// Hides `merged_id` behind `canonical_id`, carrying over the ticked items (ADR-024 §5). Neither problem may be
    /// merged already; variants of the merged problem become variants of the canonical one.
    pub fn merge_problems(&mut self, req: &MergeRequest) -> Result<()> {
        let tx = self.conn.transaction()?;
        merge_in(&tx, req)?;
        tx.commit()?;
        Ok(())
    }

    /// Undoes a merge ("Szétválasztás"): the merged problem is visible again, and what the canonical problem
    /// absorbed is removed unless the teacher has changed it since.
    pub fn split_merge(&mut self, merged_id: i32) -> Result<()> {
        let tx = self.conn.transaction()?;
        let row: Option<(i32, String)> = tx
            .query_row(
                "SELECT canonical_id, absorbed_json FROM problem_merges WHERE merged_id = ?1",
                [merged_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((canonical_id, json)) = row else {
            return Err(StoreError::NotFound);
        };
        let absorbed: Absorbed = serde_json::from_str(&json).unwrap_or_default();
        let canonical = load_problem_tx(&tx, canonical_id)?;
        crate::topics::release_links(&tx, canonical_id, &absorbed.topics)?;
        if !absorbed.tags.is_empty() {
            let gone: HashSet<String> = absorbed.tags.iter().map(|t| t.to_lowercase()).collect();
            let keep: Vec<String> = canonical
                .cimkek
                .iter()
                .filter(|t| !gone.contains(&t.to_lowercase()))
                .cloned()
                .collect();
            set_tags(&tx, canonical_id, &keep)?;
        }
        if let Some(h) = &absorbed.chapter_hint
            && canonical.chapter_hint.as_ref() == Some(h)
        {
            tx.execute(
                "UPDATE problems SET chapter_hint = NULL WHERE id = ?1",
                [canonical_id],
            )?;
        }
        if !absorbed.figures.is_empty() {
            // Only figures still identical to the variant's copy go back: one the teacher edited after the merge
            // exists nowhere else, so it stays.
            let merged = load_problem_tx(&tx, merged_id)?;
            let gone: Vec<String> = absorbed
                .figures
                .iter()
                .filter(|id| {
                    let mine = canonical.diagrams.iter().find(|f| f.id() == id.as_str());
                    let theirs = merged.diagrams.iter().find(|f| f.id() == id.as_str());
                    mine.is_some() && mine == theirs
                })
                .cloned()
                .collect();
            let figures: Vec<&Figure> = canonical
                .diagrams
                .iter()
                .filter(|f| !gone.iter().any(|i| i == f.id()))
                .collect();
            let doc = without_figure_nodes(canonical.content_doc.clone(), &gone);
            tx.execute(
                "UPDATE problems SET diagrams = ?2, content_doc = ?3 WHERE id = ?1",
                params![
                    canonical_id,
                    serde_json::to_string(&figures)
                        .map_err(|e| StoreError::Corrupt { what: e.to_string() })?,
                    doc.to_string()
                ],
            )?;
        }
        tx.execute(
            "UPDATE problems SET merged_into = NULL WHERE id = ?1",
            [merged_id],
        )?;
        tx.execute("DELETE FROM problem_merges WHERE merged_id = ?1", [merged_id])?;
        touch(&tx, canonical_id)?;
        tx.commit()?;
        Ok(())
    }

    /// "Nem ugyanaz": the pair is never proposed again.
    pub fn dismiss_duplicate(&mut self, a: i32, b: i32) -> Result<()> {
        if a == b {
            return Err(StoreError::invalid("b_id"));
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO duplicate_dismissals (a_id, b_id, dismissed_at)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            [a.min(b), a.max(b)],
        )?;
        Ok(())
    }

    /// The problems merged into `canonical_id`, oldest merge first.
    pub fn merged_variants(&self, canonical_id: i32) -> Result<Vec<MergedVariant>> {
        let rows: Vec<(i32, Option<String>, String)> = self
            .conn
            .prepare(
                "SELECT merged_id, subset_part, merged_at FROM problem_merges WHERE canonical_id = ?1
                 ORDER BY merged_at, merged_id",
            )?
            .query_map([canonical_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let ids: Vec<i32> = rows.iter().map(|r| r.0).collect();
        let cards = self.cards(&ids)?;
        Ok(rows
            .into_iter()
            .zip(cards)
            .map(|((_, subset_part, merged_at), card)| MergedVariant {
                card,
                subset_part,
                merged_at,
            })
            .collect())
    }
}

/// Whether a problem about to be inserted is fuller than the stored, not merged problem `existing` (the pack
/// importer keeps the official version when the teacher's copy came first).
pub(crate) fn prepared_is_fuller(
    conn: &Connection,
    p: &crate::problems::Prepared,
    existing: i32,
) -> Result<bool> {
    if is_merged(conn, existing)? {
        return Ok(false);
    }
    let content: Value = serde_json::from_str(&p.content_json).unwrap_or(Value::Null);
    let incoming = Facts::new(
        None,
        p.guide_json.is_some(),
        p.input.solution_origin,
        p.solution_json.is_some(),
        &content,
        &p.input.diagrams,
        p.input.official_points.is_some(),
        &p.plain_text,
    );
    Ok(fuller(&incoming, &load_stored(conn, existing)?.facts).0.is_gt())
}

/// [`Store::merge_problems`] inside the caller's transaction (also used by the pack importer).
pub(crate) fn merge_in(conn: &Connection, req: &MergeRequest) -> Result<()> {
    if req.canonical_id == req.merged_id {
        return Err(StoreError::invalid("merged_id"));
    }
    let subset = req
        .subset_part
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    if subset
        .as_deref()
        .is_some_and(|s| s.chars().count() != 1 || !s.chars().all(|c| c.is_ascii_lowercase()))
    {
        return Err(StoreError::invalid("subset_part"));
    }
    if is_merged(conn, req.canonical_id)? {
        return Err(StoreError::invalid("canonical_id"));
    }
    if is_merged(conn, req.merged_id)? {
        return Err(StoreError::invalid("merged_id"));
    }
    // The merged problem's own variants move to the new canonical problem. What they once added stays on the
    // merged problem (which keeps it, hidden), so their absorbed record is emptied: a later split of one of
    // them then never removes anything from the new canonical problem.
    conn.execute(
        "UPDATE problems SET merged_into = ?2 WHERE merged_into = ?1",
        params![req.merged_id, req.canonical_id],
    )?;
    conn.execute(
        "UPDATE problem_merges SET canonical_id = ?2, absorbed_json = '{}' WHERE canonical_id = ?1",
        params![req.merged_id, req.canonical_id],
    )?;
    let canonical = load_problem_tx(conn, req.canonical_id)?;
    let merged = load_problem_tx(conn, req.merged_id)?;
    let mut absorbed = Absorbed::default();

    if req.absorb_tags {
        let have: HashSet<String> = canonical.cimkek.iter().map(|t| t.to_lowercase()).collect();
        absorbed.tags = merged
            .cimkek
            .iter()
            .filter(|t| !have.contains(&t.to_lowercase()))
            .cloned()
            .collect();
        if !absorbed.tags.is_empty() {
            let mut all = load_tags(conn, req.canonical_id)?;
            all.extend(absorbed.tags.iter().cloned());
            set_tags(conn, req.canonical_id, &all)?;
        }
    }
    let merged_topics = crate::topics::problem_topic_ids(conn, req.merged_id)?;
    absorbed.topics = crate::topics::absorb_links(conn, req.canonical_id, &merged_topics)?;
    if req.absorb_chapter_hint
        && canonical.chapter_hint.is_none()
        && let Some(h) = merged.chapter_hint.clone()
    {
        conn.execute(
            "UPDATE problems SET chapter_hint = ?2 WHERE id = ?1",
            params![req.canonical_id, h],
        )?;
        absorbed.chapter_hint = Some(h);
    }
    if req.absorb_figures && canonical.diagrams.is_empty() && !merged.diagrams.is_empty() {
        absorbed.figures = merged.diagrams.iter().map(|f| f.id().to_string()).collect();
        let doc = with_figure_nodes(canonical.content_doc.clone(), &absorbed.figures);
        conn.execute(
            "UPDATE problems SET diagrams = ?2, content_doc = ?3 WHERE id = ?1",
            params![
                req.canonical_id,
                serde_json::to_string(&merged.diagrams)
                    .map_err(|e| StoreError::Corrupt { what: e.to_string() })?,
                doc.to_string()
            ],
        )?;
    }
    conn.execute(
        "UPDATE problems SET merged_into = ?2 WHERE id = ?1",
        params![req.merged_id, req.canonical_id],
    )?;
    touch(conn, req.canonical_id)?;
    conn.execute(
        "INSERT INTO problem_merges (canonical_id, merged_id, absorbed_json, subset_part, merged_at)
         VALUES (?1, ?2, ?3, ?4, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
        params![
            req.canonical_id,
            req.merged_id,
            serde_json::to_string(&absorbed).map_err(|e| StoreError::Corrupt { what: e.to_string() })?,
            subset
        ],
    )?;
    Ok(())
}

/// A merge or split changed the canonical problem's tags, chapter or figures.
fn touch(conn: &Connection, id: i32) -> Result<()> {
    conn.execute(
        "UPDATE problems SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

fn load_problem_tx(conn: &Connection, id: i32) -> Result<crate::model::Problem> {
    crate::problems::load_problem(conn, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(id: i32) -> Facts {
        Facts {
            id: Some(id),
            scoring_guide: false,
            official_solution: false,
            has_solution: false,
            sub_parts: 0,
            parametric_figures: 0,
            figures: 0,
            official_points: false,
            text_len: 10,
        }
    }

    #[test]
    fn completeness_order_follows_the_adr() {
        let plain = facts(1);
        let solved = Facts {
            has_solution: true,
            ..facts(2)
        };
        assert_eq!(
            fuller(&solved, &plain),
            (Ordering::Greater, FullerReason::HasSolution)
        );
        let official = Facts {
            official_solution: true,
            has_solution: true,
            ..facts(3)
        };
        assert_eq!(
            fuller(&solved, &official),
            (Ordering::Less, FullerReason::OfficialSolution)
        );
        // A guide beats everything below it, even more sub-parts.
        let guide = Facts {
            scoring_guide: true,
            ..facts(4)
        };
        let parts = Facts {
            sub_parts: 3,
            has_solution: true,
            official_solution: true,
            ..facts(5)
        };
        assert_eq!(
            fuller(&guide, &parts),
            (Ordering::Greater, FullerReason::ScoringGuide)
        );
        // Only the id differs: the older stays.
        assert_eq!(
            fuller(&facts(7), &facts(9)),
            (Ordering::Greater, FullerReason::Older)
        );
        let unsaved = Facts { id: None, ..facts(1) };
        assert_eq!(fuller(&unsaved, &facts(9)), (Ordering::Less, FullerReason::Older));
    }

    #[test]
    fn numbers_are_single_tokens_in_any_decimal_spelling() {
        assert_eq!(
            tokens("Mennyi 3,5 + 2.25? Árvíztűrő"),
            ["mennyi", "3.5", "2.25", "arvizturo"]
        );
        assert_eq!(tokens("P(1; 2)"), ["p", "1", "2"]);
    }

    #[test]
    fn near_match_needs_similar_words_and_the_same_numbers() {
        let a = Shape::of("Egy téglalap két oldalának aránya 3 : 5, kerülete 48 cm. Mekkora a területe?");
        let b = Shape::of("Egy téglalap két oldalának aránya 3 : 5, kerülete 48 cm. Mekkora a területe ?");
        let c = Shape::of("Egy téglalap két oldalának aránya 3 : 5, kerülete 60 cm. Mekkora a területe?");
        assert_eq!(a.near(&b), Some(100));
        assert_eq!(a.near(&c), None, "different numbers are a different problem");
        let d = Shape::of("Egy kocka éle 3 cm, felszíne 5 cm-rel nő, 48 a térfogata. Mekkora a kerülete?");
        assert_eq!(a.near(&d), None);
    }
}
