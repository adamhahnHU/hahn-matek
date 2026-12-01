//! Worksheets: drafts and past tests (ADR-005 copy semantics, ADR-015 `WorksheetDoc`).

use rusqlite::{Connection, OptionalExtension, params};

use crate::model::{DocType, Worksheet, WorksheetDoc, WorksheetSummary};
use crate::{Result, Store, StoreError, map_row_err};

fn parse_doc(text: &str) -> Result<WorksheetDoc> {
    serde_json::from_str(text).map_err(|_| StoreError::Corrupt {
        what: "worksheet document".into(),
    })
}

fn load(conn: &Connection, id: i32) -> Result<Worksheet> {
    let (uuid, title, doc_type, doc, is_draft, updated_at) = conn
        .query_row(
            "SELECT uuid, title, doc_type, doc, is_draft, updated_at FROM worksheets WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    DocType::new(r.get::<_, String>(2)?),
                    r.get::<_, String>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .map_err(map_row_err)?;
    Ok(Worksheet {
        id: Some(id),
        uuid,
        title,
        doc_type,
        doc: parse_doc(&doc)?,
        is_draft,
        updated_at: Some(updated_at),
    })
}

fn insert(conn: &Connection, ws: &Worksheet, doc_json: &str) -> Result<i32> {
    let uuid = if ws.uuid.trim().is_empty() {
        uuid::Uuid::now_v7().to_string()
    } else {
        ws.uuid.clone()
    };
    conn.execute(
        "INSERT INTO worksheets (uuid, title, doc_type, doc, is_draft) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            uuid,
            ws.title,
            ws.doc_type.sanitized().as_str(),
            doc_json,
            ws.is_draft
        ],
    )?;
    i32::try_from(conn.last_insert_rowid()).map_err(|_| StoreError::Corrupt {
        what: "worksheet id out of range".into(),
    })
}

impl Store {
    /// "Korábbi dolgozatok": every worksheet, most recently updated first.
    pub fn list_worksheets(&self) -> Result<Vec<WorksheetSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, doc_type, doc, is_draft, updated_at FROM worksheets
             ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i32>(0)?,
                    r.get::<_, String>(1)?,
                    DocType::new(r.get::<_, String>(2)?),
                    r.get::<_, String>(3)?,
                    r.get::<_, bool>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_row_err)?;
        rows.into_iter()
            .map(|(id, title, doc_type, doc, is_draft, updated_at)| {
                let doc = parse_doc(&doc)?;
                Ok(WorksheetSummary {
                    id,
                    title,
                    doc_type,
                    item_count: u32::try_from(doc.first_items().len()).unwrap_or(u32::MAX),
                    total_points: doc.first_items().iter().filter_map(|i| i.points).sum(),
                    has_group_b: doc.groups.len() >= 2,
                    group_count: u32::try_from(doc.groups.len()).unwrap_or(u32::MAX),
                    is_draft,
                    updated_at,
                })
            })
            .collect()
    }

    pub fn get_worksheet(&self, id: i32) -> Result<Worksheet> {
        load(&self.conn, id)
    }

    /// The most recently updated draft (restored on launch).
    pub fn latest_draft(&self) -> Result<Option<Worksheet>> {
        let id: Option<i32> = self
            .conn
            .query_row(
                "SELECT id FROM worksheets WHERE is_draft = 1 ORDER BY updated_at DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        id.map(|id| load(&self.conn, id)).transpose()
    }

    /// Inserts (`id == None`, UUIDv7 assigned when `uuid` is empty) or updates a worksheet; returns it with its
    /// id and `updated_at`.
    pub fn save_worksheet(&mut self, ws: &Worksheet) -> Result<Worksheet> {
        let doc_json = serde_json::to_string(&ws.doc).map_err(|_| StoreError::invalid("doc"))?;
        let tx = self.conn.transaction()?;
        let id = match ws.id {
            Some(id) => {
                let n = tx.execute(
                    "UPDATE worksheets SET title = ?2, doc_type = ?3, doc = ?4, is_draft = ?5,
                            uuid = CASE WHEN ?6 = '' THEN uuid ELSE ?6 END,
                            updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
                     WHERE id = ?1",
                    params![
                        id,
                        ws.title,
                        ws.doc_type.sanitized().as_str(),
                        doc_json,
                        ws.is_draft,
                        ws.uuid.trim()
                    ],
                )?;
                if n == 0 {
                    return Err(StoreError::NotFound);
                }
                id
            }
            None => insert(&tx, ws, &doc_json)?,
        };
        let saved = load(&tx, id)?;
        tx.commit()?;
        Ok(saved)
    }

    pub fn delete_worksheet(&mut self, id: i32) -> Result<()> {
        let n = self.conn.execute("DELETE FROM worksheets WHERE id = ?1", [id])?;
        if n == 0 {
            return Err(StoreError::NotFound);
        }
        Ok(())
    }

    /// Copies a worksheet as a new draft titled `"<title> (másolat)"`.
    pub fn duplicate_worksheet(&mut self, id: i32) -> Result<Worksheet> {
        let tx = self.conn.transaction()?;
        let mut ws = load(&tx, id)?;
        ws.id = None;
        ws.uuid = String::new();
        ws.title = format!("{} (másolat)", ws.title);
        ws.is_draft = true;
        let doc_json = serde_json::to_string(&ws.doc).map_err(|_| StoreError::invalid("doc"))?;
        let new_id = insert(&tx, &ws, &doc_json)?;
        let copy = load(&tx, new_id)?;
        tx.commit()?;
        Ok(copy)
    }
}
