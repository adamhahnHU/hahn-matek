//! Read-only candidate queries for the AI Feladatsor Összeállító (Addendum C, ADR-005). No new tables: one SQL
//! statement over `problems` ⋈ `sources` (+ FTS5 for keywords), with the composer's filters applied strictly.

use rusqlite::types::Value as SqlValue;

use crate::codes::DbCode;
use crate::model::{ExamPart, Problem, SourceKind, Szint, TemakorFo, Tipus};
use crate::search::fts_query;
use crate::{Result, Store, StoreError};

/// Upper bound for one candidate query (the composer returns at most 35 to the model).
pub const MAX_CANDIDATES: u32 = 100;

/// `search_bank` filters. `None` = no filter. Exam filters are strict: they require an Érettségi source.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CandidateFilter {
    pub evfolyam: Option<u8>,
    pub szint: Option<Szint>,
    pub temakor_fo: Option<TemakorFo>,
    /// `nehezseg <= nehezseg_max`.
    pub nehezseg_max: Option<u8>,
    pub tipus: Option<Tipus>,
    /// `sources.kind`; `Own` also matches problems without a source.
    pub source_kind: Option<SourceKind>,
    pub exam_year_min: Option<u16>,
    pub exam_year_max: Option<u16>,
    pub exam_part: Option<ExamPart>,
    /// Accent-insensitive FTS5 prefix search.
    pub keywords: Option<String>,
    /// Topic-tree node; its whole subtree matches (ADR-025).
    pub topic_id: Option<i32>,
    /// 1..=[`MAX_CANDIDATES`] (0 → 20).
    pub limit: u32,
}

impl Store {
    /// Problems matching every filter, easiest first (FTS rank breaks ties when keywords are given), then by id.
    pub fn compose_candidates(&self, f: &CandidateFilter) -> Result<Vec<Problem>> {
        let mut from = "FROM problems p LEFT JOIN sources s ON s.id = p.source_id".to_string();
        let mut wheres: Vec<String> = vec!["p.merged_into IS NULL".to_string()];
        let mut values: Vec<SqlValue> = Vec::new();
        let bind = |values: &mut Vec<SqlValue>, v: SqlValue| -> String {
            values.push(v);
            format!("?{}", values.len())
        };
        let fts = f.keywords.as_deref().and_then(fts_query);
        if let Some(m) = &fts {
            let ph = bind(&mut values, SqlValue::Text(m.clone()));
            from.push_str(&format!(
                " JOIN (SELECT rowid AS fid, bm25(problems_fts, 1.0, 2.0, 1.5, 1.0, 0.7, 1.0) AS score
                        FROM problems_fts WHERE problems_fts MATCH {ph}) f ON f.fid = p.id"
            ));
        }
        let text = |v: &'static str| SqlValue::Text(v.to_string());
        if let Some(v) = f.evfolyam {
            wheres.push(format!(
                "p.evfolyam = {}",
                bind(&mut values, SqlValue::Integer(v.into()))
            ));
        }
        if let Some(v) = f.szint {
            wheres.push(format!("p.szint = {}", bind(&mut values, text(v.db_code()))));
        }
        if let Some(v) = f.temakor_fo {
            wheres.push(format!("p.temakor_fo = {}", bind(&mut values, text(v.db_code()))));
        }
        if let Some(v) = f.nehezseg_max {
            wheres.push(format!(
                "p.nehezseg <= {}",
                bind(&mut values, SqlValue::Integer(v.into()))
            ));
        }
        if let Some(v) = f.tipus {
            wheres.push(format!("p.tipus = {}", bind(&mut values, text(v.db_code()))));
        }
        match f.source_kind {
            None => {}
            Some(SourceKind::Own) => wheres.push("(s.kind = 'own' OR p.source_id IS NULL)".into()),
            Some(k) => wheres.push(format!("s.kind = {}", bind(&mut values, text(k.db_code())))),
        }
        if let Some(v) = f.exam_year_min {
            wheres.push(format!(
                "s.exam_year >= {}",
                bind(&mut values, SqlValue::Integer(v.into()))
            ));
        }
        if let Some(v) = f.exam_year_max {
            wheres.push(format!(
                "s.exam_year <= {}",
                bind(&mut values, SqlValue::Integer(v.into()))
            ));
        }
        if f.exam_year_min.is_some() || f.exam_year_max.is_some() {
            wheres.push("s.kind = 'erettsegi'".into());
        }
        if let Some(v) = f.exam_part {
            wheres.push(format!("p.exam_part = {}", bind(&mut values, text(v.db_code()))));
            wheres.push("s.kind = 'erettsegi'".into());
        }
        if let Some(t) = f.topic_id {
            let ids = crate::topics::subtree_ids(self.conn(), t)?;
            if ids.is_empty() {
                wheres.push("0".into());
            } else {
                let list = ids.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
                wheres.push(format!(
                    "EXISTS (SELECT 1 FROM problem_topics ptp WHERE ptp.problem_id = p.id AND ptp.topic_id IN ({list}))"
                ));
            }
        }
        let limit = match f.limit {
            0 => 20,
            n => n.min(MAX_CANDIDATES),
        };
        let lim = bind(&mut values, SqlValue::Integer(limit.into()));
        let where_sql = if wheres.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", wheres.join(" AND "))
        };
        let order = if fts.is_some() {
            "p.nehezseg, f.score, p.id"
        } else {
            "p.nehezseg, p.id"
        };
        let sql = format!("SELECT p.id {from}{where_sql} ORDER BY {order} LIMIT {lim}");
        let mut stmt = self.conn().prepare(&sql)?;
        let ids = stmt
            .query_map(rusqlite::params_from_iter(values.iter()), |r| r.get::<_, i32>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        self.get_problems(&ids)
    }

    /// Full records for the given ids, in the given order; ids that no longer exist are skipped.
    pub fn get_problems(&self, ids: &[i32]) -> Result<Vec<Problem>> {
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            match self.get_problem(*id) {
                Ok(p) => out.push(p),
                Err(StoreError::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }
}
