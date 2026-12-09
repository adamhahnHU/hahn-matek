//! Accent-insensitive Feladatbank search (ADR-005 + Addendum A ordering rules).

use std::collections::HashMap;

use rusqlite::types::Value as SqlValue;

use crate::codes::{DbCode, code, json_col, opt_code};
use crate::model::{Ordering, ProblemCard, Scope, SearchPage, SearchQuery, SourceKind};
use crate::problems::{BADGE_COLS, badge_at, split_tags};
use crate::{Result, Store, map_row_err};

/// Default page size when `SearchQuery::limit == 0`.
pub const DEFAULT_LIMIT: u32 = 100;
/// Upper bound for one page.
pub const MAX_LIMIT: u32 = 1000;

/// Turns free teacher input into a safe FTS5 MATCH expression with prefix matching.
///
/// Every token is quoted (so FTS5 operators typed by accident are inert) and gets a `*` suffix,
/// so `terfog` finds `térfogat`. Diacritic folding happens in the tokenizer (`remove_diacritics 2`).
/// Returns `None` when the input contains no searchable characters.
pub fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// SQL `FROM … WHERE …` fragment plus its bound values.
pub(crate) struct Filter {
    from: String,
    wheres: Vec<String>,
    pub(crate) values: Vec<SqlValue>,
}

impl Filter {
    fn push(&mut self, clause: &str, v: impl Into<SqlValue>) {
        self.values.push(v.into());
        self.wheres
            .push(clause.replace('?', &format!("?{}", self.values.len())));
    }

    fn push_in(&mut self, column: &str, vals: &[u8]) {
        let mut marks = Vec::new();
        for v in vals {
            self.values.push(SqlValue::Integer(i64::from(*v)));
            marks.push(format!("?{}", self.values.len()));
        }
        self.wheres.push(format!("{column} IN ({})", marks.join(", ")));
    }

    pub(crate) fn sql(&self) -> String {
        let mut s = self.from.clone();
        if !self.wheres.is_empty() {
            s.push_str(" WHERE ");
            s.push_str(&self.wheres.join(" AND "));
        }
        s
    }
}

fn code_value<T: DbCode>(v: T) -> SqlValue {
    SqlValue::Text(v.db_code().to_string())
}

impl Store {
    /// Feladatbank search: accent-insensitive FTS5 prefix search combined with every filter in one statement.
    ///
    /// Ordering (reported in [`SearchPage::ordering`]):
    /// 1. one Érettségi paper selected (`source_id` of an Érettségi source, or year + session + level all set) →
    ///    `exam_number ASC` ([`Ordering::ExamPaper`]);
    /// 2. Érettségi scope otherwise → exam year DESC, session május < október < február, level közép < emelt,
    ///    `exam_number` ([`Ordering::ExamChronological`]);
    /// 3. keyword given → FTS rank ([`Ordering::Relevance`]);
    /// 4. else newest first ([`Ordering::Newest`]).
    ///
    /// `total` is the full match count; `limit == 0` means [`DEFAULT_LIMIT`].
    /// The `FROM … WHERE …` of a search, shared by [`Store::search`] and the topic tree counts
    /// ([`Store::topic_tree`]). `with_topic: false` ignores `q.topic_id` (counts per node are taken without it).
    pub(crate) fn match_filter(&self, q: &SearchQuery, with_topic: bool) -> Result<(Filter, bool)> {
        let fts = q.text.as_deref().and_then(fts_query);
        let mut f = Filter {
            from: "FROM problems p LEFT JOIN sources s ON s.id = p.source_id".to_string(),
            // Merged duplicates live on behind their canonical problem (ADR-024 §5).
            wheres: vec!["p.merged_into IS NULL".to_string()],
            values: Vec::new(),
        };
        if let Some(m) = &fts {
            f.values.push(SqlValue::Text(m.clone()));
            f.from.push_str(&format!(
                " JOIN (SELECT rowid AS fid, bm25(problems_fts, 1.0, 2.0, 1.5, 1.0, 0.7, 1.0) AS score
                        FROM problems_fts WHERE problems_fts MATCH ?{}) f ON f.fid = p.id",
                f.values.len()
            ));
        }
        match q.scope {
            Scope::All => {}
            Scope::Library => f.wheres.push("(s.kind IS NULL OR s.kind <> 'erettsegi')".into()),
            Scope::Erettsegi => f.wheres.push("s.kind = 'erettsegi'".into()),
        }
        if !q.evfolyam.is_empty() {
            f.push_in("p.evfolyam", &q.evfolyam);
        }
        if !q.nehezseg.is_empty() {
            f.push_in("p.nehezseg", &q.nehezseg);
        }
        if let Some(v) = q.szint {
            f.push("p.szint = ?", code_value(v));
        }
        if let Some(v) = q.temakor_fo {
            f.push("p.temakor_fo = ?", code_value(v));
        }
        let source_id = q.source_id.as_deref().filter(|s| !s.is_empty());
        if let Some(v) = source_id {
            f.push("p.source_id = ?", v.to_string());
        }
        if let Some(t) = q.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            let tag_ids = crate::problems::tag_ids(&self.conn, t)?;
            if tag_ids.is_empty() {
                f.wheres.push("0".into());
            } else {
                let list = tag_ids.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
                f.wheres.push(format!(
                    "EXISTS (SELECT 1 FROM problem_tags pt WHERE pt.problem_id = p.id AND pt.tag_id IN ({list}))"
                ));
            }
        }
        if let Some(v) = q.exam_year {
            f.push("s.exam_year = ?", i64::from(v));
        }
        if let Some(v) = q.exam_session {
            f.push("s.exam_session = ?", code_value(v));
        }
        if let Some(v) = q.exam_level {
            f.push("s.exam_level = ?", code_value(v));
        }
        if let Some(v) = q.exam_part {
            f.push("p.exam_part = ?", code_value(v));
        }

        if with_topic && let Some(t) = q.topic_id {
            let ids = crate::topics::subtree_ids(&self.conn, t)?;
            if ids.is_empty() {
                f.wheres.push("0".into());
            } else {
                let list = ids.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
                f.wheres.push(format!(
                    "EXISTS (SELECT 1 FROM problem_topics ptp WHERE ptp.problem_id = p.id AND ptp.topic_id IN ({list}))"
                ));
            }
        }
        Ok((f, fts.is_some()))
    }

    pub fn search(&self, q: &SearchQuery) -> Result<SearchPage> {
        let (f, has_fts) = self.match_filter(q, true)?;
        let source_id = q.source_id.as_deref().filter(|s| !s.is_empty());
        let single_paper = match source_id {
            Some(id) => self
                .get_source(id)
                .map(|s| s.kind == SourceKind::Erettsegi)
                .unwrap_or(false),
            None => q.exam_year.is_some() && q.exam_session.is_some() && q.exam_level.is_some(),
        };
        let (ordering, order_sql) = if single_paper {
            (Ordering::ExamPaper, "p.exam_number IS NULL, p.exam_number, p.id")
        } else if q.scope == Scope::Erettsegi {
            (
                Ordering::ExamChronological,
                "s.exam_year DESC,
                 CASE s.exam_session WHEN 'majus' THEN 0 WHEN 'oktober' THEN 1 WHEN 'februar' THEN 2 ELSE 3 END,
                 CASE s.exam_level WHEN 'kozep' THEN 0 WHEN 'emelt' THEN 1 ELSE 2 END,
                 p.exam_number IS NULL, p.exam_number, p.id",
            )
        } else if has_fts {
            (Ordering::Relevance, "f.score, p.id DESC")
        } else {
            (Ordering::Newest, "p.id DESC")
        };

        let limit = match q.limit {
            0 => DEFAULT_LIMIT,
            n => n.min(MAX_LIMIT),
        };
        let body = f.sql();
        let mut values = f.values.clone();
        values.push(SqlValue::Integer(i64::from(limit)));
        let lim_idx = values.len();
        values.push(SqlValue::Integer(i64::from(q.offset)));
        let off_idx = values.len();
        let page_sql = format!(
            "SELECT p.id, count(*) OVER () {body} ORDER BY {order_sql} LIMIT ?{lim_idx} OFFSET ?{off_idx}"
        );
        let mut stmt = self.conn.prepare(&page_sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| {
                Ok((r.get::<_, i32>(0)?, r.get::<_, u32>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let total = match rows.first() {
            Some((_, n)) => *n,
            None if q.offset > 0 => self.conn.query_row(
                &format!("SELECT count(*) {body}"),
                rusqlite::params_from_iter(f.values.iter()),
                |r| r.get(0),
            )?,
            None => 0,
        };
        let ids: Vec<i32> = rows.into_iter().map(|(id, _)| id).collect();
        Ok(SearchPage {
            total,
            offset: q.offset,
            items: self.cards(&ids)?,
            ordering,
        })
    }

    /// Loads cards for the given ids, preserving their order.
    pub(crate) fn cards(&self, ids: &[i32]) -> Result<Vec<ProblemCard>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let marks = vec!["?"; ids.len()].join(", ");
        let sql = format!(
            "SELECT p.id, p.evfolyam, p.szint, p.temakor_fo, p.temakor_al, p.nehezseg, p.tipus,
                    coalesce(p.official_points, p.ajanlott_pontszam), p.source_ref, p.exam_part, p.exam_number,
                    (SELECT group_concat(t.name, char(31)) FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
                      WHERE pt.problem_id = p.id),
                    p.content_doc, p.solution_doc IS NOT NULL, json_array_length(p.diagrams),
                    p.scoring_guide IS NOT NULL, {BADGE_COLS}
             FROM problems p LEFT JOIN sources s ON s.id = p.source_id WHERE p.id IN ({marks})"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut by_id: HashMap<i32, ProblemCard> = stmt
            .query_map(rusqlite::params_from_iter(ids.iter()), |r| {
                Ok(ProblemCard {
                    id: r.get(0)?,
                    evfolyam: r.get(1)?,
                    szint: code(r, 2)?,
                    temakor_fo: code(r, 3)?,
                    temakor_al: r.get(4)?,
                    nehezseg: r.get(5)?,
                    tipus: code(r, 6)?,
                    points: r.get(7)?,
                    source_ref: r.get(8)?,
                    exam_part: opt_code(r, 9)?,
                    exam_number: r.get(10)?,
                    cimkek: split_tags(r.get(11)?),
                    content_doc: json_col(r, 12)?,
                    has_solution: r.get(13)?,
                    figure_count: r.get(14)?,
                    has_official_solution: r.get(15)?,
                    source: badge_at(r, 16)?,
                })
            })?
            .map(|c| c.map(|c| (c.id, c)))
            .collect::<rusqlite::Result<_>>()
            .map_err(map_row_err)?;
        Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::fts_query;

    #[test]
    fn builds_prefix_query_and_neutralizes_operators() {
        assert_eq!(
            fts_query("másodfokú egyenlet").as_deref(),
            Some("\"másodfokú\"* \"egyenlet\"*")
        );
        assert_eq!(
            fts_query("NOT \"x\" OR (y)").as_deref(),
            Some("\"NOT\"* \"x\"* \"OR\"* \"y\"*")
        );
        assert_eq!(fts_query("  ;; ").as_deref(), None);
    }
}
