-- Hahn-Matek schema v1 (ADR-005). Do not edit after the first release; add 0002_*.sql instead.

CREATE TABLE sources (
    id           TEXT PRIMARY KEY,                       -- slug, e.g. 'sokszinu-mat-10'
    title        TEXT NOT NULL,
    short_label  TEXT NOT NULL,
    category     TEXT NOT NULL CHECK (category IN ('tankonyv','feladatgyujtemeny','erettsegi','sajat','egyeb')),
    authors      TEXT,
    grade_hint   INTEGER CHECK (grade_hint IS NULL OR grade_hint BETWEEN 9 AND 12),
    edition_year TEXT,
    isbn         TEXT,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE assets (
    id         INTEGER PRIMARY KEY,
    sha256     TEXT NOT NULL UNIQUE,
    rel_path   TEXT NOT NULL,                            -- relative to the assets/ directory
    mime       TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('diagram_svg','figure','photo_raw','photo_enhanced','crop')),
    width      INTEGER,
    height     INTEGER,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE problems (
    id                INTEGER PRIMARY KEY,               -- visible display id (#1042)
    uuid              TEXT NOT NULL UNIQUE,              -- UUIDv7, stable across packs/backups
    evfolyam          INTEGER NOT NULL CHECK (evfolyam BETWEEN 9 AND 12),
    szint             TEXT NOT NULL CHECK (szint IN ('kozepszint','emelt')),
    temakor_fo        TEXT NOT NULL CHECK (temakor_fo IN (
                          'gondolkodasi_modszerek','szamelmelet_algebra','fuggvenyek_analizis',
                          'geometria','valoszinuseg_statisztika')),
    temakor_al        TEXT,
    nehezseg          INTEGER NOT NULL CHECK (nehezseg BETWEEN 1 AND 5),
    tipus             TEXT NOT NULL CHECK (tipus IN ('gyakorlo','temazaro','beugro')),
    source_id         TEXT REFERENCES sources(id) ON DELETE SET NULL ON UPDATE CASCADE,
    source_ref        TEXT,
    chapter_hint      TEXT,
    external_id       TEXT,                              -- identity inside a Problem Pack
    ajanlott_pontszam INTEGER CHECK (ajanlott_pontszam IS NULL OR ajanlott_pontszam >= 0),
    content_doc       TEXT NOT NULL,                     -- Tiptap/ProseMirror JSON
    solution_doc      TEXT,                              -- Tiptap/ProseMirror JSON (Modellmegoldás)
    plain_text        TEXT NOT NULL DEFAULT '',          -- readable text incl. math, indexed by FTS
    diagrams          TEXT NOT NULL DEFAULT '[]',        -- JSON array of diagram descriptors
    content_hash      TEXT NOT NULL,
    origin_hash       TEXT,                              -- content_hash at import time (detects local edits)
    created_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at        TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    UNIQUE (source_id, external_id)
);
CREATE INDEX problems_filter_idx ON problems (evfolyam, szint, temakor_fo, nehezseg);
CREATE INDEX problems_source_idx ON problems (source_id, chapter_hint);
CREATE INDEX problems_hash_idx   ON problems (content_hash);

CREATE TABLE tags (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE problem_tags (
    problem_id INTEGER NOT NULL REFERENCES problems(id) ON DELETE CASCADE,
    tag_id     INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (problem_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX problem_tags_tag_idx ON problem_tags (tag_id);

CREATE TABLE worksheets (
    id         INTEGER PRIMARY KEY,
    uuid       TEXT NOT NULL UNIQUE,
    title      TEXT NOT NULL DEFAULT '',
    doc_type   TEXT NOT NULL CHECK (doc_type IN ('temazaro','gyakorlo')),
    doc        TEXT NOT NULL,                            -- JSON: header flags, layout, groups.A/B, solutions
    is_draft   INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE inbox_jobs (
    job_id              TEXT PRIMARY KEY,                -- UUIDv7
    idempotency_key     TEXT NOT NULL UNIQUE,            -- telegram:<chat_id>:<message_id> | sha256:<bytes>
    source              TEXT NOT NULL CHECK (source IN ('telegram_bot','desktop_file_drop')),
    batch_id            TEXT,                            -- Telegram media_group_id
    received_at         TEXT NOT NULL,
    teacher_hint        TEXT,
    raw_image_path      TEXT NOT NULL,
    enhanced_image_path TEXT,
    status              TEXT NOT NULL CHECK (status IN (
                            'received','preprocessed','ocr_running','awaiting_review',
                            'committed','discarded','failed')),
    ocr_result          TEXT,                            -- JSON per SPEC §4.1
    error_message_hu    TEXT,
    committed_problem_id INTEGER REFERENCES problems(id) ON DELETE SET NULL,
    updated_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX inbox_jobs_status_idx ON inbox_jobs (status, received_at);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- Accent-insensitive search (ADR-005). remove_diacritics 2 folds Hungarian ő/ű correctly.
CREATE VIRTUAL TABLE problems_fts USING fts5 (
    plain_text, temakor_al, chapter_hint, source_ref, source_title, tags,
    content = '',
    contentless_delete = 1,
    tokenize = 'unicode61 remove_diacritics 2'
);

-- FTS row id == problems.id. Source title and tags are denormalized into the index.
CREATE TRIGGER problems_fts_ai AFTER INSERT ON problems BEGIN
    INSERT INTO problems_fts (rowid, plain_text, temakor_al, chapter_hint, source_ref, source_title, tags)
    VALUES (new.id, new.plain_text, new.temakor_al, new.chapter_hint, new.source_ref,
            (SELECT title || ' ' || short_label FROM sources WHERE id = new.source_id), '');
END;

CREATE TRIGGER problems_fts_ad AFTER DELETE ON problems BEGIN
    DELETE FROM problems_fts WHERE rowid = old.id;
END;

CREATE TRIGGER problems_fts_au AFTER UPDATE OF plain_text, temakor_al, chapter_hint, source_ref, source_id ON problems BEGIN
    DELETE FROM problems_fts WHERE rowid = old.id;
    INSERT INTO problems_fts (rowid, plain_text, temakor_al, chapter_hint, source_ref, source_title, tags)
    VALUES (new.id, new.plain_text, new.temakor_al, new.chapter_hint, new.source_ref,
            (SELECT title || ' ' || short_label FROM sources WHERE id = new.source_id),
            (SELECT coalesce(group_concat(t.name, ' '), '') FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
              WHERE pt.problem_id = new.id));
END;

-- Re-index when a problem's tags change.
CREATE TRIGGER problem_tags_fts_ai AFTER INSERT ON problem_tags BEGIN
    DELETE FROM problems_fts WHERE rowid = new.problem_id;
    INSERT INTO problems_fts (rowid, plain_text, temakor_al, chapter_hint, source_ref, source_title, tags)
    SELECT p.id, p.plain_text, p.temakor_al, p.chapter_hint, p.source_ref,
           (SELECT title || ' ' || short_label FROM sources WHERE id = p.source_id),
           (SELECT coalesce(group_concat(t.name, ' '), '') FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
             WHERE pt.problem_id = p.id)
    FROM problems p WHERE p.id = new.problem_id;
END;

CREATE TRIGGER problem_tags_fts_ad AFTER DELETE ON problem_tags BEGIN
    DELETE FROM problems_fts WHERE rowid = old.problem_id;
    INSERT INTO problems_fts (rowid, plain_text, temakor_al, chapter_hint, source_ref, source_title, tags)
    SELECT p.id, p.plain_text, p.temakor_al, p.chapter_hint, p.source_ref,
           (SELECT title || ' ' || short_label FROM sources WHERE id = p.source_id),
           (SELECT coalesce(group_concat(t.name, ' '), '') FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
             WHERE pt.problem_id = p.id)
    FROM problems p WHERE p.id = old.problem_id;
END;
