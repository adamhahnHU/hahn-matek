//! Problems: validation, normalization, persistence, facets (SPEC §3.3, §5.2, ADR-005/006).

use std::collections::{BTreeSet, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::codes::{Code, code, json_col, opt, opt_code, opt_json_col};
use crate::model::{
    Facets, Figure, Problem, ProblemInput, SaveProblemResult, SourceBadge, SubtopicFacet, TemakorFo,
};
use crate::sources::source_exists;
use crate::{Result, Store, StoreError, map_row_err, sha256_hex};

/// The seeded NAT 2020 subtopic list (SPEC §3.2), per branch, in curriculum order.
pub fn nat_subtopics(branch: TemakorFo) -> &'static [&'static str] {
    match branch {
        TemakorFo::GondolkodasiModszerek => &[
            "Részhalmazok",
            "Halmazműveletek",
            "Venn-ábrák",
            "Logikai műveletek",
            "Permutáció",
            "Variáció",
            "Kombináció",
            "Skatulya-elv",
            "Egyszerű gráfok",
        ],
        TemakorFo::SzamelmeletAlgebra => &[
            "Oszthatóság",
            "Prímfelbontás",
            "Lnko, lkkt",
            "Hatványozás",
            "Gyökvonás",
            "Logaritmus azonosságai",
            "Elsőfokú egyenletek és egyenlőtlenségek",
            "Másodfokú egyenletek és egyenlőtlenségek",
            "Egyenletrendszerek",
            "Törtes egyenletek",
            "Négyzetgyökös egyenletek",
            "Abszolútértékes egyenletek",
            "Exponenciális egyenletek",
            "Logaritmikus egyenletek",
        ],
        TemakorFo::FuggvenyekAnalizis => &[
            "Függvénytranszformációk",
            "Értelmezési tartomány, értékkészlet",
            "Lineáris függvények",
            "Másodfokú függvények",
            "Négyzetgyökfüggvény",
            "Abszolútérték-függvény",
            "Exponenciális függvények",
            "Logaritmusfüggvények",
            "Szögfüggvények",
            "Számtani sorozatok",
            "Mértani sorozatok",
            "Kamatoskamat-számítás",
            "Differenciálszámítás",
            "Integrálszámítás",
        ],
        TemakorFo::Geometria => &[
            "Háromszögek",
            "Négyszögek",
            "Sokszögek",
            "Nevezetes vonalak",
            "Területszámítás",
            "Pitagorasz-tétel",
            "Thálész-tétel",
            "Hasonlóság",
            "Szögfüggvények derékszögű háromszögben",
            "Szinusztétel",
            "Koszinusztétel",
            "Térgeometria",
            "Vektorok",
            "Az egyenes egyenlete",
            "A kör egyenlete",
        ],
        TemakorFo::ValoszinusegStatisztika => &[
            "Statisztikai mutatók",
            "Diagramok",
            "Klasszikus valószínűségi modell",
            "Feltételes valószínűség",
            "Binomiális eloszlás",
        ],
    }
}

/// A validated, normalized problem ready to be written.
pub(crate) struct Prepared {
    pub input: ProblemInput,
    pub content_json: String,
    pub solution_json: Option<String>,
    pub diagrams_json: String,
    /// Normalized official scoring guide (JSON), ADR-020.
    pub guide_json: Option<String>,
    pub plain_text: String,
    pub content_hash: String,
    pub tags: Vec<String>,
    /// Teacher-facing Hungarian notation warnings from normalization.
    pub warnings_hu: Vec<String>,
}

fn is_doc(v: &Value) -> bool {
    v.get("type").and_then(Value::as_str) == Some("doc")
}

/// Fingerprint for dedup: sha256 of the folded plain text with whitespace collapsed. Documents without any text
/// (e.g. a figure only) fall back to their canonical normalized JSON so they never collide with each other.
pub(crate) fn content_hash(plain_text: &str, normalized_doc: &Value) -> String {
    let folded = hm_math_core::fold(plain_text);
    let collapsed = folded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        sha256_hex(normalized_doc.to_string().as_bytes())
    } else {
        sha256_hex(collapsed.as_bytes())
    }
}

fn clean_text(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Validates ranges, normalizes all math (INV-02), computes plain text and the content hash.
pub(crate) fn prepare(conn: &Connection, input: &ProblemInput) -> Result<Prepared> {
    if !(9..=12).contains(&input.evfolyam) {
        return Err(StoreError::invalid("evfolyam"));
    }
    if !(1..=5).contains(&input.nehezseg) {
        return Err(StoreError::invalid("nehezseg"));
    }
    if input.exam_number.is_some_and(|n| !(1..=30).contains(&n)) {
        return Err(StoreError::invalid("exam_number"));
    }
    if input
        .exam_paper
        .as_deref()
        .map(str::trim)
        .is_some_and(|p| !p.is_empty() && !crate::sources::is_valid_slug(p))
    {
        return Err(StoreError::invalid("exam_paper"));
    }
    if !is_doc(&input.content_doc) {
        return Err(StoreError::invalid("content_doc"));
    }
    if input.solution_doc.as_ref().is_some_and(|d| !is_doc(d)) {
        return Err(StoreError::invalid("solution_doc"));
    }
    let mut ids = HashSet::new();
    for f in &input.diagrams {
        if f.id().trim().is_empty() || !ids.insert(f.id().to_string()) {
            return Err(StoreError::invalid("diagrams"));
        }
    }
    let mut tags: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for t in &input.cimkek {
        let t = t.trim();
        if t.is_empty() || t.chars().count() > 60 {
            return Err(StoreError::invalid("cimkek"));
        }
        if seen.insert(t.to_lowercase()) {
            tags.push(t.to_string());
        }
    }
    let source_id = clean_text(&input.source_id);
    if let Some(sid) = &source_id
        && !source_exists(conn, sid)?
    {
        return Err(StoreError::invalid("source_id"));
    }

    let content = hm_math_core::doc::normalize_doc(&input.content_doc);
    // Official scoring guide (ADR-020): every Markdown-math string goes through the shared normalizer; an empty guide
    // is dropped; the flattened guide stands in as `solution_doc` when none was given.
    let mut guide_warnings = Vec::new();
    let guide = input
        .scoring_guide
        .clone()
        .filter(|g| !g.is_empty())
        .map(|mut g| {
            g.for_each_md_mut(|md| {
                let (n, w) = hm_math_core::normalize_text(md.trim());
                guide_warnings.extend(w.into_iter().map(|w| w.message_hu));
                *md = n;
            });
            g
        });
    let flattened = match (&input.solution_doc, &guide) {
        (None, Some(g)) => Some(hm_math_core::doc::from_markdown_math(&g.to_markdown_math()).doc),
        _ => None,
    };
    let solution = input
        .solution_doc
        .as_ref()
        .or(flattened.as_ref())
        .map(hm_math_core::doc::normalize_doc);
    let mut warnings_hu: Vec<String> = content.warnings.iter().map(|w| w.message_hu.clone()).collect();
    warnings_hu.extend(guide_warnings);
    if let Some(s) = &solution {
        warnings_hu.extend(s.warnings.iter().map(|w| w.message_hu.clone()));
    }
    let plain_text = hm_math_core::doc::plain_text(&content.doc);
    let hash = content_hash(&plain_text, &content.doc);
    let diagrams_json =
        serde_json::to_string(&input.diagrams).map_err(|_| StoreError::invalid("diagrams"))?;
    let guide_json = guide
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| StoreError::invalid("scoring_guide"))?;
    let solution_origin = match (&guide, input.solution_origin) {
        (Some(_), None) => Some(crate::model::SolutionOrigin::Official),
        (_, o) => o,
    };

    let mut normalized_input = input.clone();
    normalized_input.source_id = source_id;
    normalized_input.temakor_al = clean_text(&input.temakor_al);
    normalized_input.source_ref = clean_text(&input.source_ref);
    normalized_input.chapter_hint = clean_text(&input.chapter_hint);
    normalized_input.cimkek = tags.clone();
    normalized_input.content_doc = content.doc.clone();
    normalized_input.solution_doc = solution.as_ref().map(|s| s.doc.clone());
    normalized_input.scoring_guide = guide;
    normalized_input.solution_origin = solution_origin;

    Ok(Prepared {
        content_json: content.doc.to_string(),
        solution_json: solution.map(|s| s.doc.to_string()),
        input: normalized_input,
        diagrams_json,
        guide_json,
        plain_text,
        content_hash: hash,
        tags,
        warnings_hu,
    })
}

/// Inserts a prepared problem; returns its id.
pub(crate) fn insert_prepared(
    conn: &Connection,
    p: &Prepared,
    external_id: Option<&str>,
    origin_hash: Option<&str>,
) -> Result<i32> {
    let i = &p.input;
    conn.execute(
        "INSERT INTO problems (uuid, evfolyam, szint, temakor_fo, temakor_al, nehezseg, tipus, source_id,
                               source_ref, chapter_hint, external_id, ajanlott_pontszam, content_doc,
                               solution_doc, plain_text, diagrams, content_hash, origin_hash,
                               exam_part, exam_number, official_points, scoring_guide, solution_origin,
                               exam_paper)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21,
                 ?22, ?23, ?24)",
        params![
            uuid::Uuid::now_v7().to_string(),
            i.evfolyam,
            Code(i.szint),
            Code(i.temakor_fo),
            i.temakor_al,
            i.nehezseg,
            Code(i.tipus),
            i.source_id,
            i.source_ref,
            i.chapter_hint,
            external_id,
            i.ajanlott_pontszam,
            p.content_json,
            p.solution_json,
            p.plain_text,
            p.diagrams_json,
            p.content_hash,
            origin_hash,
            opt(i.exam_part),
            i.exam_number,
            i.official_points,
            p.guide_json,
            opt(i.solution_origin),
            i.exam_paper.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        ],
    )?;
    let id = i32::try_from(conn.last_insert_rowid()).map_err(|_| StoreError::Corrupt {
        what: "problem id out of range".into(),
    })?;
    set_tags(conn, id, &p.tags)?;
    crate::topics::sync_problem(
        conn,
        id,
        i.temakor_fo,
        i.temakor_al.as_deref(),
        crate::topics::Assign::from_input(i),
    )?;
    Ok(id)
}

/// Overwrites a problem's metadata and content. `origin_hash`: `Some` replaces it (pack update), `None` keeps it
/// (teacher edit — the differing hash marks the problem as edited locally).
pub(crate) fn update_prepared(
    conn: &Connection,
    id: i32,
    p: &Prepared,
    origin_hash: Option<&str>,
) -> Result<()> {
    let i = &p.input;
    let n = conn.execute(
        "UPDATE problems SET evfolyam = ?2, szint = ?3, temakor_fo = ?4, temakor_al = ?5, nehezseg = ?6,
                tipus = ?7, source_id = ?8, source_ref = ?9, chapter_hint = ?10, ajanlott_pontszam = ?11,
                content_doc = ?12, solution_doc = ?13, plain_text = ?14, diagrams = ?15, content_hash = ?16,
                origin_hash = coalesce(?17, origin_hash), exam_part = ?18, exam_number = ?19,
                official_points = ?20, scoring_guide = ?21, solution_origin = ?22,
                exam_paper = CASE WHEN ?23 IS NULL THEN exam_paper ELSE nullif(?23, '') END,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE id = ?1",
        params![
            id,
            i.evfolyam,
            Code(i.szint),
            Code(i.temakor_fo),
            i.temakor_al,
            i.nehezseg,
            Code(i.tipus),
            i.source_id,
            i.source_ref,
            i.chapter_hint,
            i.ajanlott_pontszam,
            p.content_json,
            p.solution_json,
            p.plain_text,
            p.diagrams_json,
            p.content_hash,
            origin_hash,
            opt(i.exam_part),
            i.exam_number,
            i.official_points,
            p.guide_json,
            opt(i.solution_origin),
            i.exam_paper.as_deref().map(str::trim),
        ],
    )?;
    if n == 0 {
        return Err(StoreError::NotFound);
    }
    set_tags(conn, id, &p.tags)?;
    crate::topics::sync_problem(
        conn,
        id,
        i.temakor_fo,
        i.temakor_al.as_deref(),
        crate::topics::Assign::from_input(i),
    )
}

/// Replaces a problem's tag set (only touches the relation — and so the FTS row — when it changed).
pub(crate) fn set_tags(conn: &Connection, problem_id: i32, tags: &[String]) -> Result<()> {
    let current: BTreeSet<String> = load_tags(conn, problem_id)?
        .into_iter()
        .map(|t| t.to_lowercase())
        .collect();
    let wanted: BTreeSet<String> = tags.iter().map(|t| t.to_lowercase()).collect();
    if current == wanted {
        return Ok(());
    }
    conn.execute("DELETE FROM problem_tags WHERE problem_id = ?1", [problem_id])?;
    for t in tags {
        let tag_id = match tag_ids(conn, t)?.first() {
            Some(id) => *id,
            None => {
                conn.execute("INSERT INTO tags (name) VALUES (?1)", [t])?;
                conn.last_insert_rowid()
            }
        };
        conn.execute(
            "INSERT OR IGNORE INTO problem_tags (problem_id, tag_id) VALUES (?1, ?2)",
            params![problem_id, tag_id],
        )?;
    }
    Ok(())
}

/// Ids of tags whose name equals `name` ignoring (Unicode) case — SQLite's NOCASE only folds ASCII, so `Ősz`
/// and `ősz` are matched here.
pub(crate) fn tag_ids(conn: &Connection, name: &str) -> Result<Vec<i64>> {
    let wanted = name.trim().to_lowercase();
    let mut stmt = conn.prepare_cached("SELECT id, name FROM tags")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut ids = Vec::new();
    for row in rows {
        let (id, n) = row?;
        if n.to_lowercase() == wanted {
            ids.push(id);
        }
    }
    Ok(ids)
}

pub(crate) fn load_tags(conn: &Connection, problem_id: i32) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.name FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
         WHERE pt.problem_id = ?1 ORDER BY t.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([problem_id], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
}

/// Splits a `group_concat(name, char(31))` column into a sorted tag list.
pub(crate) fn split_tags(joined: Option<String>) -> Vec<String> {
    let mut tags: Vec<String> = joined
        .unwrap_or_default()
        .split('\u{1f}')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    tags.sort_by_key(|t| t.to_lowercase());
    tags
}

/// Badge columns `s.id, s.short_label, s.kind, s.exam_year, s.exam_session, s.exam_level` starting at `idx`.
pub(crate) fn badge_at(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<SourceBadge>> {
    let Some(id) = r.get::<_, Option<String>>(idx)? else {
        return Ok(None);
    };
    Ok(Some(SourceBadge {
        id,
        short_label: r.get(idx + 1)?,
        kind: code(r, idx + 2)?,
        exam_year: r.get(idx + 3)?,
        exam_session: opt_code(r, idx + 4)?,
        exam_level: opt_code(r, idx + 5)?,
    }))
}

pub(crate) const BADGE_COLS: &str = "s.id, s.short_label, s.kind, s.exam_year, s.exam_session, s.exam_level";

pub(crate) fn figures_col(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Vec<Figure>> {
    let text: String = r.get(idx)?;
    serde_json::from_str(&text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e)))
}

/// Reads the `scoring_guide` JSON column (NULL → `None`).
pub(crate) fn guide_col(
    r: &rusqlite::Row<'_>,
    idx: usize,
) -> rusqlite::Result<Option<crate::model::ScoringGuide>> {
    match r.get::<_, Option<String>>(idx)? {
        None => Ok(None),
        Some(text) => serde_json::from_str(&text).map(Some).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
        }),
    }
}

pub(crate) fn load_problem(conn: &Connection, id: i32) -> Result<Problem> {
    let sql = format!(
        "SELECT p.id, p.uuid, p.evfolyam, p.szint, p.temakor_fo, p.temakor_al, p.nehezseg, p.tipus,
                p.source_id, p.source_ref, p.chapter_hint, p.ajanlott_pontszam, p.exam_part, p.exam_number,
                p.official_points, p.content_doc, p.solution_doc, p.diagrams, p.plain_text, p.created_at,
                p.updated_at, p.scoring_guide, p.solution_origin, p.exam_paper, p.merged_into, {BADGE_COLS}
         FROM problems p LEFT JOIN sources s ON s.id = p.source_id WHERE p.id = ?1"
    );
    let mut problem = conn
        .query_row(&sql, [id], |r| {
            Ok(Problem {
                id: r.get(0)?,
                uuid: r.get(1)?,
                evfolyam: r.get(2)?,
                szint: code(r, 3)?,
                temakor_fo: code(r, 4)?,
                temakor_al: r.get(5)?,
                nehezseg: r.get(6)?,
                tipus: code(r, 7)?,
                source_id: r.get(8)?,
                source_ref: r.get(9)?,
                chapter_hint: r.get(10)?,
                ajanlott_pontszam: r.get(11)?,
                exam_part: opt_code(r, 12)?,
                exam_number: r.get(13)?,
                official_points: r.get(14)?,
                content_doc: json_col(r, 15)?,
                solution_doc: opt_json_col(r, 16)?,
                diagrams: figures_col(r, 17)?,
                plain_text: r.get(18)?,
                created_at: r.get(19)?,
                updated_at: r.get(20)?,
                scoring_guide: guide_col(r, 21)?,
                solution_origin: opt_code(r, 22)?,
                exam_paper: r.get(23)?,
                merged_into: r.get(24)?,
                source: badge_at(r, 25)?,
                cimkek: Vec::new(),
                topics: Vec::new(),
            })
        })
        .map_err(map_row_err)?;
    problem.cimkek = load_tags(conn, id)?;
    problem.topics = crate::topics::problem_topic_refs(conn, id)?;
    Ok(problem)
}

/// Another problem with the same content fingerprint.
pub(crate) fn find_by_hash(conn: &Connection, hash: &str, except: Option<i32>) -> Result<Option<i32>> {
    Ok(conn
        .query_row(
            "SELECT id FROM problems WHERE content_hash = ?1 AND (?2 IS NULL OR id <> ?2)
             ORDER BY id LIMIT 1",
            params![hash, except],
            |r| r.get(0),
        )
        .optional()?)
}

impl Store {
    pub fn get_problem(&self, id: i32) -> Result<Problem> {
        load_problem(&self.conn, id)
    }

    /// Creates (`input.id == None`) or updates a problem. Math is normalized, `plain_text` / `content_hash`
    /// recomputed; `similar_to` reports another problem with identical normalized content (SPEC §5.2).
    pub fn save_problem(&mut self, input: &ProblemInput) -> Result<SaveProblemResult> {
        let tx = self.conn.transaction()?;
        let prepared = prepare(&tx, input)?;
        let id = match input.id {
            Some(id) => {
                update_prepared(&tx, id, &prepared, None)?;
                id
            }
            None => insert_prepared(&tx, &prepared, None, None)?,
        };
        let similar_to = find_by_hash(&tx, &prepared.content_hash, Some(id))?;
        let problem = load_problem(&tx, id)?;
        tx.commit()?;
        Ok(SaveProblemResult { problem, similar_to })
    }

    pub fn delete_problem(&mut self, id: i32) -> Result<()> {
        let n = self.conn.execute("DELETE FROM problems WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Values for the filter dropdowns.
    pub fn facets(&self) -> Result<Facets> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT s.exam_year FROM sources s
             WHERE s.kind = 'erettsegi' AND s.exam_year IS NOT NULL
               AND EXISTS (SELECT 1 FROM problems p WHERE p.source_id = s.id)
             ORDER BY s.exam_year DESC",
        )?;
        let exam_years = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<u16>>>()?;

        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT temakor_fo, temakor_al FROM problems
             WHERE temakor_al IS NOT NULL AND temakor_al <> ''
             ORDER BY temakor_al COLLATE NOCASE",
        )?;
        let in_use = stmt
            .query_map([], |r| Ok((code::<TemakorFo>(r, 0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_row_err)?;
        let mut subtopics = Vec::new();
        for branch in TemakorFo::ALL {
            let seeded = nat_subtopics(branch);
            subtopics.extend(seeded.iter().map(|name| SubtopicFacet {
                temakor_fo: branch,
                name: (*name).to_string(),
            }));
            for (b, name) in &in_use {
                if *b == branch && !seeded.iter().any(|s| s.to_lowercase() == name.to_lowercase()) {
                    subtopics.push(SubtopicFacet {
                        temakor_fo: branch,
                        name: name.clone(),
                    });
                }
            }
        }

        let mut stmt = self.conn.prepare(
            "SELECT t.name FROM tags t WHERE EXISTS (SELECT 1 FROM problem_tags pt WHERE pt.tag_id = t.id)
             ORDER BY t.name COLLATE NOCASE",
        )?;
        let tags = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(Facets {
            exam_years,
            subtopics,
            tags,
        })
    }
}
