//! `hm-store` — local data sovereignty layer (INV-03, ADR-005).
//!
//! Owns `matek.db`: migrations, the `sources` registry, problems, worksheets, settings, the capture inbox and
//! accent-insensitive FTS5 search, plus the `*.hahnpack.zip` importer (ADR-006) and the built-in starter bank
//! (ADR-015 §4), which is installed through that importer.
//!
//! API overview (all methods on [`Store`]; reads take `&self`, writes `&mut self` and run in one transaction):
//! - sources: [`Store::list_sources`], [`Store::get_source`], [`Store::save_source`], [`Store::delete_source`]
//! - problems: [`Store::search`], [`Store::get_problem`], [`Store::save_problem`], [`Store::delete_problem`],
//!   [`Store::facets`]
//! - topic tree (ADR-025): [`Store::topic_tree`], [`Store::create_topic`], [`Store::rename_topic`],
//!   [`Store::move_topic`], [`Store::merge_topics`], [`Store::delete_topic`], [`Store::undo_topic_change`],
//!   [`Store::set_problem_topics`], [`Store::preview_topic_path`]
//! - worksheets: [`Store::list_worksheets`], [`Store::get_worksheet`], [`Store::latest_draft`],
//!   [`Store::save_worksheet`], [`Store::delete_worksheet`], [`Store::duplicate_worksheet`]
//! - capture inbox: [`inbox`] (`ingest_inbox_batch`, `list_inbox_jobs`, …)
//! - settings: [`Store::get_setting`], [`Store::set_setting`]
//! - packs: [`pack::import_pack_zip`], [`pack::import_pack`]; starter bank: [`seed::install_starter_bank`]

mod codes;
pub mod compose;
pub mod dedup;
mod doctypes;
pub mod exam_ref;
pub mod inbox;
mod migrations;
pub mod model;
pub mod pack;
mod problems;
pub mod search;
pub mod seed;
mod sources;
pub mod topics;
mod worksheets;

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

pub use migrations::SCHEMA_VERSION;
pub use pack::PackError;
pub use problems::nat_subtopics;

/// Store errors. Variants have stable meanings; the app layer maps them to IPC codes
/// (`NotFound` → `not_found`, `InvalidInput` → `invalid_input { field }`, everything else → `storage`, packs →
/// their Hungarian [`PackError::message_hu`]).
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database schema version {found} is newer than this program supports ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },
    /// The requested record does not exist.
    #[error("not found")]
    NotFound,
    /// Input rejected by validation; `field` names the offending field (model field name).
    #[error("invalid input: {field}")]
    InvalidInput { field: String },
    /// Stored data could not be decoded (e.g. a damaged document column).
    #[error("stored data is damaged: {what}")]
    Corrupt { what: String },
    #[error("file system error: {0}")]
    Io(#[from] std::io::Error),
    /// A Problem Pack could not be imported (nothing was committed).
    #[error("problem pack rejected: {0}")]
    Pack(#[from] PackError),
}

impl StoreError {
    pub(crate) fn invalid(field: &str) -> Self {
        StoreError::InvalidInput {
            field: field.to_string(),
        }
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// `matek.db` → `matek.db.bak-v4`.
pub fn backup_path(path: &Path, version: i64) -> std::path::PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".bak-v{version}"));
    path.with_file_name(name)
}

/// Handle to the local database.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (or creates) the database file, applies pragmas and pending migrations.
    ///
    /// Before migrating an existing database, a copy is written next to it (`<file>.bak-v<old version>`,
    /// ADR-024 §6); it is removed at the next start that finds the database already current.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 0 && version < SCHEMA_VERSION {
            let backup = backup_path(path, version);
            if backup.exists() {
                std::fs::remove_file(&backup)?;
            }
            conn.execute("VACUUM INTO ?1", [backup.to_string_lossy().as_ref()])?;
        } else if version == SCHEMA_VERSION {
            for old in 1..SCHEMA_VERSION {
                let backup = backup_path(path, old);
                if backup.exists() {
                    // Best effort: a backup that cannot be removed is harmless.
                    let _ = std::fs::remove_file(&backup);
                }
            }
        }
        Self::init(conn)
    }

    /// In-memory database for tests and tooling.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        migrations::apply(&mut conn)?;
        topics::ensure_seeded(&mut conn)?;
        Ok(Self { conn })
    }

    /// Raw connection access for crate-internal modules and integration tests.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Small summary used by the desktop status bar.
    pub fn counts(&self) -> Result<model::Counts> {
        let problems = self
            .conn
            .query_row("SELECT count(*) FROM problems", [], |r| r.get(0))?;
        let sources = self
            .conn
            .query_row("SELECT count(*) FROM sources", [], |r| r.get(0))?;
        let inbox_pending = self.conn.query_row(
            "SELECT count(*) FROM inbox_jobs WHERE status IN ('awaiting_review','preprocessed','failed')",
            [],
            |r| r.get(0),
        )?;
        let worksheets = self
            .conn
            .query_row("SELECT count(*) FROM worksheets", [], |r| r.get(0))?;
        Ok(model::Counts {
            problems,
            sources,
            inbox_pending,
            worksheets,
        })
    }

    // ------------------------------------------------------------------ settings

    /// Reads a key/value setting (never secrets, see ADR-009).
    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Inserts or replaces a key/value setting.
    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        if key.trim().is_empty() {
            return Err(StoreError::invalid("key"));
        }
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

/// Lowercase hex SHA-256.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Maps a rusqlite conversion failure from a JSON column to [`StoreError::Corrupt`].
pub(crate) fn map_row_err(e: rusqlite::Error) -> StoreError {
    match e {
        rusqlite::Error::FromSqlConversionFailure(..) | rusqlite::Error::InvalidColumnType(..) => {
            StoreError::Corrupt { what: e.to_string() }
        }
        rusqlite::Error::QueryReturnedNoRows => StoreError::NotFound,
        other => StoreError::Sqlite(other),
    }
}
