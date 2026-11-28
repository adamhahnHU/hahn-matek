//! `hm-store` — local data sovereignty layer (INV-03, ADR-005).
//!
//! Owns `matek.db`: migrations, the `sources` registry, problems, worksheets, the capture inbox and
//! accent-insensitive FTS5 search. Phase 3 adds the `*.hahnpack.zip` importer (ADR-006).

mod migrations;
pub mod model;
pub mod search;

use std::path::Path;

use rusqlite::Connection;

pub use migrations::SCHEMA_VERSION;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database schema version {found} is newer than this program supports ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Handle to the local database.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Opens (or creates) the database file, applies pragmas and pending migrations.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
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
}
