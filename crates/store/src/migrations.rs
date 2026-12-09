//! Embedded SQL migrations tracked with `PRAGMA user_version` (ADR-005).

use rusqlite::Connection;

use crate::{Result, StoreError};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_erettsegi.sql"),
    include_str!("../migrations/0003_doc_types.sql"),
    include_str!("../migrations/0004_scoring_guide.sql"),
    include_str!("../migrations/0005_paper_identity_merges.sql"),
    include_str!("../migrations/0006_topic_tree.sql"),
];

/// Schema version after all embedded migrations are applied.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub(crate) fn apply(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(StoreError::SchemaTooNew {
            found: current,
            supported: SCHEMA_VERSION,
        });
    }
    for (idx, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", idx as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}
