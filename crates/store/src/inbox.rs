//! Capture Inbox persistence (`inbox_jobs`, SPEC §4.1, ADR-010).
//!
//! The Telegram bridge relies on [`Store::ingest_inbox_batch`]: new jobs and the `telegram.last_update_id` offset are
//! written in **one** SQLite transaction, so a crash can never leave an acknowledged update without its job (lost
//! photo) nor a job whose update is fetched again (duplicate). `idempotency_key` is `UNIQUE` as a second guard.

use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, Store, StoreError, map_row_err};

/// Lifecycle of a capture job (SPEC §4.1 `status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Received,
    Preprocessed,
    OcrRunning,
    AwaitingReview,
    Committed,
    Discarded,
    Failed,
}

impl JobStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            JobStatus::Received => "received",
            JobStatus::Preprocessed => "preprocessed",
            JobStatus::OcrRunning => "ocr_running",
            JobStatus::AwaitingReview => "awaiting_review",
            JobStatus::Committed => "committed",
            JobStatus::Discarded => "discarded",
            JobStatus::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "received" => JobStatus::Received,
            "preprocessed" => JobStatus::Preprocessed,
            "ocr_running" => JobStatus::OcrRunning,
            "awaiting_review" => JobStatus::AwaitingReview,
            "committed" => JobStatus::Committed,
            "discarded" => JobStatus::Discarded,
            "failed" => JobStatus::Failed,
            _ => return None,
        })
    }
}

/// Where a capture job came from (SPEC §4.1 `source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobSource {
    TelegramBot,
    DesktopFileDrop,
}

impl JobSource {
    pub fn as_str(self) -> &'static str {
        match self {
            JobSource::TelegramBot => "telegram_bot",
            JobSource::DesktopFileDrop => "desktop_file_drop",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "telegram_bot" => Some(JobSource::TelegramBot),
            "desktop_file_drop" => Some(JobSource::DesktopFileDrop),
            _ => None,
        }
    }
}

/// Settings key of the highest acknowledged Telegram `update_id`.
pub const TELEGRAM_OFFSET_KEY: &str = "telegram.last_update_id";

/// A job to insert (status starts as `received`).
#[derive(Debug, Clone, PartialEq)]
pub struct NewInboxJob {
    /// UUIDv7.
    pub job_id: String,
    /// `telegram:<chat_id>:<message_id>` or `sha256:<hex of bytes>`.
    pub idempotency_key: String,
    pub source: JobSource,
    pub batch_id: Option<String>,
    /// RFC 3339.
    pub received_at: String,
    pub teacher_hint: Option<String>,
    /// Relative to `assets/`.
    pub raw_image_path: String,
}

/// One stored job.
#[derive(Debug, Clone, PartialEq)]
pub struct InboxRow {
    pub job_id: String,
    pub idempotency_key: String,
    pub source: JobSource,
    pub batch_id: Option<String>,
    pub received_at: String,
    pub teacher_hint: Option<String>,
    pub raw_image_path: String,
    pub enhanced_image_path: Option<String>,
    pub status: JobStatus,
    /// JSON written by the OCR step.
    pub ocr_result: Option<Value>,
    pub error_message_hu: Option<String>,
    pub committed_problem_id: Option<i32>,
    pub updated_at: String,
}

const COLUMNS: &str = "job_id, idempotency_key, source, batch_id, received_at, teacher_hint, raw_image_path, \
     enhanced_image_path, status, ocr_result, error_message_hu, committed_problem_id, updated_at";

fn corrupt(what: &str) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        0,
        rusqlite::types::Type::Text,
        Box::new(StoreError::Corrupt { what: what.into() }),
    )
}

fn row_to_job(r: &Row<'_>) -> rusqlite::Result<InboxRow> {
    let source: String = r.get(2)?;
    let status: String = r.get(8)?;
    let ocr: Option<String> = r.get(9)?;
    Ok(InboxRow {
        job_id: r.get(0)?,
        idempotency_key: r.get(1)?,
        source: JobSource::parse(&source).ok_or_else(|| corrupt("inbox source"))?,
        batch_id: r.get(3)?,
        received_at: r.get(4)?,
        teacher_hint: r.get(5)?,
        raw_image_path: r.get(6)?,
        enhanced_image_path: r.get(7)?,
        status: JobStatus::parse(&status).ok_or_else(|| corrupt("inbox status"))?,
        ocr_result: match ocr {
            Some(s) => Some(serde_json::from_str(&s).map_err(|_| corrupt("inbox ocr_result"))?),
            None => None,
        },
        error_message_hu: r.get(10)?,
        committed_problem_id: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

fn insert_job(tx: &rusqlite::Transaction<'_>, job: &NewInboxJob) -> Result<bool> {
    let n = tx.execute(
        "INSERT OR IGNORE INTO inbox_jobs
            (job_id, idempotency_key, source, batch_id, received_at, teacher_hint, raw_image_path, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'received')",
        params![
            job.job_id,
            job.idempotency_key,
            job.source.as_str(),
            job.batch_id,
            job.received_at,
            job.teacher_hint,
            job.raw_image_path
        ],
    )?;
    Ok(n == 1)
}

impl Store {
    /// True when a job with this idempotency key already exists (checked before downloading a photo again).
    pub fn inbox_has_key(&self, key: &str) -> Result<bool> {
        Ok(self
            .conn()
            .query_row(
                "SELECT 1 FROM inbox_jobs WHERE idempotency_key = ?1",
                [key],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Inserts one job; `false` when its idempotency key already exists (nothing changed).
    pub fn insert_inbox_job(&mut self, job: &NewInboxJob) -> Result<bool> {
        Ok(self.ingest_inbox_batch(std::slice::from_ref(job), None)?[0])
    }

    /// Atomically inserts `jobs` and advances the offset setting (`(key, value)`, never moves backwards).
    /// Returns, per job, whether it was newly inserted (`false` = duplicate idempotency key, ignored).
    pub fn ingest_inbox_batch(
        &mut self,
        jobs: &[NewInboxJob],
        offset: Option<(&str, i64)>,
    ) -> Result<Vec<bool>> {
        let tx = self.conn.transaction()?;
        let mut inserted = Vec::with_capacity(jobs.len());
        for job in jobs {
            inserted.push(insert_job(&tx, job)?);
        }
        if let Some((key, value)) = offset {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, CAST(?2 AS TEXT))
                 ON CONFLICT(key) DO UPDATE SET value =
                    CAST(MAX(CAST(settings.value AS INTEGER), CAST(excluded.value AS INTEGER)) AS TEXT)",
                params![key, value],
            )?;
        }
        tx.commit()?;
        Ok(inserted)
    }

    /// The job with this idempotency key, if any.
    pub fn find_inbox_job_by_key(&self, key: &str) -> Result<Option<InboxRow>> {
        self.conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM inbox_jobs WHERE idempotency_key = ?1"),
                [key],
                row_to_job,
            )
            .optional()
            .map_err(map_row_err)
    }

    pub fn get_inbox_job(&self, job_id: &str) -> Result<InboxRow> {
        self.conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM inbox_jobs WHERE job_id = ?1"),
                [job_id],
                row_to_job,
            )
            .map_err(map_row_err)
    }

    /// Newest first; `committed` / `discarded` only when `include_done`.
    pub fn list_inbox_jobs(&self, include_done: bool) -> Result<Vec<InboxRow>> {
        let filter = if include_done {
            ""
        } else {
            "WHERE status NOT IN ('committed','discarded')"
        };
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {COLUMNS} FROM inbox_jobs {filter} ORDER BY received_at DESC, job_id DESC"
        ))?;
        let rows = stmt.query_map([], row_to_job)?;
        rows.map(|r| r.map_err(map_row_err)).collect()
    }

    /// Oldest first (processing order).
    pub fn list_inbox_jobs_by_status(&self, status: JobStatus) -> Result<Vec<InboxRow>> {
        let mut stmt = self.conn().prepare(&format!(
            "SELECT {COLUMNS} FROM inbox_jobs WHERE status = ?1 ORDER BY received_at, job_id"
        ))?;
        let rows = stmt.query_map([status.as_str()], row_to_job)?;
        rows.map(|r| r.map_err(map_row_err)).collect()
    }

    fn touch(&mut self, sql: &str, args: impl rusqlite::Params) -> Result<()> {
        if self.conn.execute(sql, args)? == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Sets the status and the (Hungarian) error / waiting note; `None` clears it.
    pub fn set_inbox_status(
        &mut self,
        job_id: &str,
        status: JobStatus,
        error_hu: Option<&str>,
    ) -> Result<()> {
        self.touch(
            &format!("UPDATE inbox_jobs SET status = ?2, error_message_hu = ?3, updated_at = {NOW} WHERE job_id = ?1"),
            params![job_id, status.as_str(), error_hu],
        )
    }

    /// Records the cleaned image and moves the job to `preprocessed`.
    pub fn set_inbox_enhanced(&mut self, job_id: &str, enhanced_path: &str) -> Result<()> {
        self.touch(
            &format!(
                "UPDATE inbox_jobs SET enhanced_image_path = ?2, status = 'preprocessed', error_message_hu = NULL,
                    updated_at = {NOW} WHERE job_id = ?1"
            ),
            params![job_id, enhanced_path],
        )
    }

    /// Stores the OCR result and moves the job to `awaiting_review`.
    pub fn set_inbox_ocr_result(&mut self, job_id: &str, result: &Value) -> Result<()> {
        let json = serde_json::to_string(result).map_err(|_| StoreError::invalid("ocr_result"))?;
        self.touch(
            &format!(
                "UPDATE inbox_jobs SET ocr_result = ?2, status = 'awaiting_review', error_message_hu = NULL,
                    updated_at = {NOW} WHERE job_id = ?1"
            ),
            params![job_id, json],
        )
    }

    /// Applies an album caption to every member that has no hint yet.
    pub fn set_inbox_batch_hint(&mut self, batch_id: &str, hint: &str) -> Result<()> {
        self.conn.execute(
            &format!(
                "UPDATE inbox_jobs SET teacher_hint = ?2, updated_at = {NOW}
                 WHERE batch_id = ?1 AND teacher_hint IS NULL"
            ),
            params![batch_id, hint],
        )?;
        Ok(())
    }

    /// `committed` (with the new bank problem, if the teacher saved it) or `discarded` (`problem_id` ignored).
    pub fn finish_inbox_job(
        &mut self,
        job_id: &str,
        status: JobStatus,
        problem_id: Option<i32>,
    ) -> Result<()> {
        if !matches!(status, JobStatus::Committed | JobStatus::Discarded) {
            return Err(StoreError::invalid("status"));
        }
        let problem_id = if status == JobStatus::Committed {
            problem_id
        } else {
            None
        };
        self.touch(
            &format!(
                "UPDATE inbox_jobs SET status = ?2, committed_problem_id = ?3, error_message_hu = NULL,
                    updated_at = {NOW} WHERE job_id = ?1"
            ),
            params![job_id, status.as_str(), problem_id],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(n: u32, key: &str) -> NewInboxJob {
        NewInboxJob {
            job_id: format!("job-{n}"),
            idempotency_key: key.to_string(),
            source: JobSource::TelegramBot,
            batch_id: None,
            received_at: format!("2026-11-29T10:00:0{n}Z"),
            teacher_hint: None,
            raw_image_path: format!("inbox/job-{n}_raw.jpg"),
        }
    }

    #[test]
    fn batch_inserts_jobs_and_offset_together_and_ignores_duplicates() {
        let mut s = Store::open_in_memory().unwrap();
        let r = s
            .ingest_inbox_batch(
                &[job(1, "telegram:1:1"), job(2, "telegram:1:2")],
                Some((TELEGRAM_OFFSET_KEY, 10)),
            )
            .unwrap();
        assert_eq!(r, vec![true, true]);
        assert_eq!(s.get_setting(TELEGRAM_OFFSET_KEY).unwrap().as_deref(), Some("10"));
        // Redelivery after a crash: same keys again, lower offset → nothing new, offset never moves back.
        let r = s
            .ingest_inbox_batch(&[job(3, "telegram:1:1")], Some((TELEGRAM_OFFSET_KEY, 5)))
            .unwrap();
        assert_eq!(r, vec![false]);
        assert_eq!(s.get_setting(TELEGRAM_OFFSET_KEY).unwrap().as_deref(), Some("10"));
        assert_eq!(s.list_inbox_jobs(true).unwrap().len(), 2);
        assert!(s.inbox_has_key("telegram:1:2").unwrap());
        assert!(!s.inbox_has_key("telegram:1:9").unwrap());
    }

    #[test]
    fn lifecycle_and_listing() {
        let mut s = Store::open_in_memory().unwrap();
        s.insert_inbox_job(&job(1, "a")).unwrap();
        s.insert_inbox_job(&job(2, "b")).unwrap();
        // newest first
        let ids: Vec<_> = s
            .list_inbox_jobs(false)
            .unwrap()
            .into_iter()
            .map(|j| j.job_id)
            .collect();
        assert_eq!(ids, ["job-2", "job-1"]);
        s.set_inbox_enhanced("job-1", "inbox/job-1_enhanced.png").unwrap();
        s.set_inbox_status(
            "job-1",
            JobStatus::Preprocessed,
            Some("Feldolgozás AI-val, ha lesz internet"),
        )
        .unwrap();
        let j = s.get_inbox_job("job-1").unwrap();
        assert_eq!(j.status, JobStatus::Preprocessed);
        assert!(j.error_message_hu.is_some());
        s.set_inbox_ocr_result("job-1", &serde_json::json!({"confidence": 0.9}))
            .unwrap();
        let j = s.get_inbox_job("job-1").unwrap();
        assert_eq!(j.status, JobStatus::AwaitingReview);
        assert_eq!(j.error_message_hu, None);
        assert_eq!(j.ocr_result.unwrap()["confidence"], 0.9);
        s.finish_inbox_job("job-1", JobStatus::Discarded, None).unwrap();
        assert_eq!(s.list_inbox_jobs(false).unwrap().len(), 1);
        assert_eq!(s.list_inbox_jobs(true).unwrap().len(), 2);
        assert_eq!(
            s.counts().unwrap().inbox_pending,
            0,
            "received jobs are not yet pending review"
        );
        assert!(matches!(s.get_inbox_job("nope"), Err(StoreError::NotFound)));
        assert!(matches!(
            s.finish_inbox_job("job-2", JobStatus::Failed, None),
            Err(StoreError::InvalidInput { .. })
        ));
    }

    #[test]
    fn album_caption_applies_to_whole_batch() {
        let mut s = Store::open_in_memory().unwrap();
        for (n, key) in [(1, "a"), (2, "b"), (3, "c")] {
            let mut j = job(n, key);
            j.batch_id = Some("album-1".into());
            if n == 2 {
                j.teacher_hint = Some("saját".into());
            }
            s.insert_inbox_job(&j).unwrap();
        }
        s.set_inbox_batch_hint("album-1", "Sokszínű 11. 84/3").unwrap();
        let hints: Vec<_> = s
            .list_inbox_jobs_by_status(JobStatus::Received)
            .unwrap()
            .into_iter()
            .map(|j| j.teacher_hint.unwrap())
            .collect();
        assert_eq!(hints, ["Sokszínű 11. 84/3", "saját", "Sokszínű 11. 84/3"]);
    }
}
