-- Hahn-Matek schema v3 (ADR-018): document types are data (Beállítások → Dokumentumtípusok), so `worksheets.doc_type`
-- holds any type id instead of the closed ('temazaro','gyakorlo') set. SQLite cannot drop a CHECK constraint, so the
-- table is rebuilt (same columns, ids and values). Runs inside the migration transaction. Nothing references
-- `worksheets` (no foreign keys, triggers or extra indexes; the `uuid` UNIQUE index is recreated with the table).
-- Do not edit after release; add 0004_*.sql instead.

CREATE TABLE worksheets_new (
    id         INTEGER PRIMARY KEY,
    uuid       TEXT NOT NULL UNIQUE,
    title      TEXT NOT NULL DEFAULT '',
    doc_type   TEXT NOT NULL CHECK (length(doc_type) BETWEEN 1 AND 64),
    doc        TEXT NOT NULL,                            -- JSON (WorksheetDoc)
    is_draft   INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

INSERT INTO worksheets_new (id, uuid, title, doc_type, doc, is_draft, created_at, updated_at)
    SELECT id, uuid, title, doc_type, doc, is_draft, created_at, updated_at FROM worksheets;

DROP TABLE worksheets;
ALTER TABLE worksheets_new RENAME TO worksheets;
