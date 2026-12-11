//! `sources` registry (SPEC §3.3 + Addendum A).

use rusqlite::{Connection, OptionalExtension, params};

use crate::codes::{Code, code, opt, opt_code};
use crate::model::{Source, SourceKind};
use crate::{Result, Store, StoreError, map_row_err};

const SOURCE_COLS: &str = "s.id, s.title, s.short_label, s.category, s.kind, s.authors, s.grade_hint,
    s.edition_year, s.isbn, s.exam_year, s.exam_session, s.exam_level,
    (SELECT count(*) FROM problems p WHERE p.source_id = s.id AND p.merged_into IS NULL), s.exam_variant, s.exam_date, s.exam_variant_no";

fn row_to_source(r: &rusqlite::Row<'_>) -> rusqlite::Result<Source> {
    Ok(Source {
        id: r.get(0)?,
        title: r.get(1)?,
        short_label: r.get(2)?,
        category: code(r, 3)?,
        kind: code(r, 4)?,
        authors: r.get(5)?,
        grade_hint: r.get(6)?,
        edition_year: r.get(7)?,
        isbn: r.get(8)?,
        exam_year: r.get(9)?,
        exam_session: opt_code(r, 10)?,
        exam_level: opt_code(r, 11)?,
        problem_count: r.get(12)?,
        exam_variant: opt_code(r, 13)?,
        exam_date: r.get(14)?,
        exam_variant_no: r.get(15)?,
    })
}

/// `^[a-z0-9][a-z0-9-]{1,80}$`
pub(crate) fn is_valid_slug(id: &str) -> bool {
    let bytes = id.as_bytes();
    (2..=81).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

fn optional_text(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// `YYYY-MM-DD` with a plausible month and day.
fn is_iso_day(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && d[..4].bytes().all(|c| c.is_ascii_digit())
        && d[5..7].parse::<u8>().is_ok_and(|m| (1..=12).contains(&m))
        && d[8..10].parse::<u8>().is_ok_and(|x| (1..=31).contains(&x))
}

/// Validates a source record (shared by `save_source` and the pack importer).
pub(crate) fn validate_source(s: &Source) -> Result<()> {
    if !is_valid_slug(&s.id) {
        return Err(StoreError::invalid("id"));
    }
    if s.title.trim().is_empty() {
        return Err(StoreError::invalid("title"));
    }
    let label = s.short_label.trim();
    if label.is_empty() || label.chars().count() > 24 {
        return Err(StoreError::invalid("short_label"));
    }
    if s.grade_hint.is_some_and(|g| !(9..=12).contains(&g)) {
        return Err(StoreError::invalid("grade_hint"));
    }
    if s.exam_year.is_some_and(|y| !(1990..=2100).contains(&y)) {
        return Err(StoreError::invalid("exam_year"));
    }
    if s.exam_variant_no.is_some_and(|n| !(1..=9).contains(&n)) {
        return Err(StoreError::invalid("exam_variant_no"));
    }
    if s.exam_date.as_deref().is_some_and(|d| !is_iso_day(d)) {
        return Err(StoreError::invalid("exam_date"));
    }
    if s.kind != SourceKind::Erettsegi {
        for (set, field) in [
            (s.exam_year.is_some(), "exam_year"),
            (s.exam_session.is_some(), "exam_session"),
            (s.exam_level.is_some(), "exam_level"),
            (s.exam_variant.is_some(), "exam_variant"),
            (s.exam_date.is_some(), "exam_date"),
            (s.exam_variant_no.is_some(), "exam_variant_no"),
        ] {
            if set {
                return Err(StoreError::invalid(field));
            }
        }
    }
    Ok(())
}

/// Upserts a validated source (problem_count is ignored).
pub(crate) fn upsert_source(conn: &Connection, s: &Source) -> Result<()> {
    conn.execute(
        "INSERT INTO sources (id, title, short_label, category, kind, authors, grade_hint, edition_year, isbn,
                              exam_year, exam_session, exam_level, exam_variant, exam_date, exam_variant_no)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT(id) DO UPDATE SET
            title = excluded.title, short_label = excluded.short_label, category = excluded.category,
            kind = excluded.kind, authors = excluded.authors, grade_hint = excluded.grade_hint,
            edition_year = excluded.edition_year, isbn = excluded.isbn, exam_year = excluded.exam_year,
            exam_session = excluded.exam_session, exam_level = excluded.exam_level,
            exam_variant = excluded.exam_variant, exam_date = excluded.exam_date,
            exam_variant_no = excluded.exam_variant_no,
            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
        params![
            s.id,
            s.title.trim(),
            s.short_label.trim(),
            Code(s.category),
            Code(s.kind),
            optional_text(&s.authors),
            s.grade_hint,
            optional_text(&s.edition_year),
            optional_text(&s.isbn),
            s.exam_year,
            opt(s.exam_session),
            opt(s.exam_level),
            opt(s.exam_variant),
            s.exam_date.as_deref(),
            s.exam_variant_no,
        ],
    )?;
    Ok(())
}

pub(crate) fn source_exists(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row("SELECT 1 FROM sources WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some())
}

/// Slug from a title (`Sokszínű Matematika 10.` → `sokszinu-matematika-10`), unique within the registry.
fn derive_slug(conn: &Connection, title: &str) -> Result<String> {
    let folded = hm_math_core::fold(title);
    let mut slug = String::new();
    for ch in folded.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            slug.push(ch);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let mut slug: String = slug.trim_matches('-').chars().take(60).collect();
    slug = slug.trim_end_matches('-').to_string();
    if slug.len() < 2 {
        slug = "forras".to_string();
    }
    let mut candidate = slug.clone();
    let mut n = 2;
    while source_exists(conn, &candidate)? {
        candidate = format!("{slug}-{n}");
        n += 1;
    }
    Ok(candidate)
}

impl Store {
    /// All sources with their problem counts, Érettségi papers newest first after the other sources.
    pub fn list_sources(&self) -> Result<Vec<Source>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SOURCE_COLS} FROM sources s
             ORDER BY s.kind = 'erettsegi', s.exam_year DESC,
                      CASE s.exam_session WHEN 'majus' THEN 0 WHEN 'oktober' THEN 1 ELSE 2 END,
                      s.exam_level, s.title COLLATE NOCASE"
        ))?;
        let rows = stmt.query_map([], row_to_source)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_row_err)
    }

    pub fn get_source(&self, id: &str) -> Result<Source> {
        self.conn
            .query_row(
                &format!("SELECT {SOURCE_COLS} FROM sources s WHERE s.id = ?1"),
                [id],
                row_to_source,
            )
            .map_err(map_row_err)
    }

    /// Creates or updates a source (upsert by `id`). An empty `id` derives a unique slug from the title.
    /// Validation: slug id, non-empty title, `short_label` ≤ 24 characters, exam fields only with kind `erettsegi`.
    pub fn save_source(&mut self, source: &Source) -> Result<Source> {
        let mut s = source.clone();
        if s.id.trim().is_empty() {
            if s.title.trim().is_empty() {
                return Err(StoreError::invalid("title"));
            }
            s.id = derive_slug(&self.conn, &s.title)?;
        }
        validate_source(&s)?;
        upsert_source(&self.conn, &s)?;
        self.get_source(&s.id)
    }

    /// Deletes a source; its problems stay in the bank with `source_id = NULL`.
    pub fn delete_source(&mut self, id: &str) -> Result<()> {
        let n = self.conn.execute("DELETE FROM sources WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }
}

/// Sets (or clears) a source's general grading notes (the Érettségi útmutató's "Fontos tudnivalók", ADR-020).
pub(crate) fn set_grading_notes(conn: &Connection, id: &str, notes_md: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE sources SET grading_notes_md = ?2 WHERE id = ?1",
        params![id, notes_md],
    )?;
    Ok(())
}

impl Store {
    /// The source's general grading notes (Markdown-math), if any (ADR-020).
    pub fn source_grading_notes(&self, id: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT grading_notes_md FROM sources WHERE id = ?1", [id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .flatten())
    }

    /// Stores the source's general grading notes, normalized through the shared Markdown-math normalizer.
    pub fn set_source_grading_notes(&mut self, id: &str, notes_md: Option<&str>) -> Result<()> {
        let normalized = notes_md
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| hm_math_core::normalize_text(n).0);
        set_grading_notes(&self.conn, id, normalized.as_deref())
    }
}
