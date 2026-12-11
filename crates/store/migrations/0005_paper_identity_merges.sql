-- Hahn-Matek schema v5 (ADR-024): érettségi paper identity, reversible duplicate merges, dismissed duplicate pairs.
-- Backward compatible: only adds nullable columns, tables and indexes. Do not edit after release; add 0006_*.sql.

-- Which paper of a session a source is (NULL for non-érettségi sources and for pre-v5 main papers = 'fo').
ALTER TABLE sources ADD COLUMN exam_variant TEXT
    CHECK (exam_variant IS NULL OR exam_variant IN ('fo','id','potlo','minta'));
-- ISO day of the paper, where known (2005-05-28).
ALTER TABLE sources ADD COLUMN exam_date TEXT
    CHECK (exam_date IS NULL OR exam_date GLOB '[0-9][0-9][0-9][0-9]-[0-1][0-9]-[0-3][0-9]');
-- Sample paper number, or the order of same-session main papers (2005 May: 1, 2, 3).
ALTER TABLE sources ADD COLUMN exam_variant_no INTEGER
    CHECK (exam_variant_no IS NULL OR exam_variant_no BETWEEN 1 AND 9);

-- The érettségi paper a problem cites when it lives in another source (the teacher's coded label `3/050528/7.)`):
-- a paper slug from the registry, not a foreign key (the paper need not be in the bank). With `exam_number` it is
-- the exam key of duplicate detection.
ALTER TABLE problems ADD COLUMN exam_paper TEXT;
CREATE INDEX problems_exam_paper_idx ON problems (exam_paper, exam_number) WHERE exam_paper IS NOT NULL;

-- A merged duplicate points at the canonical (fuller) problem; it is hidden from the bank but never deleted.
ALTER TABLE problems ADD COLUMN merged_into INTEGER REFERENCES problems(id) ON DELETE SET NULL;
CREATE INDEX problems_merged_idx ON problems (merged_into) WHERE merged_into IS NOT NULL;

-- One row per merge: what the canonical problem absorbed (tags, notes, figures …), so a split can undo it.
CREATE TABLE problem_merges (
    canonical_id  INTEGER NOT NULL REFERENCES problems(id) ON DELETE CASCADE,
    merged_id     INTEGER NOT NULL REFERENCES problems(id) ON DELETE CASCADE,
    absorbed_json TEXT    NOT NULL DEFAULT '{}',
    -- The merged problem is one sub-part of the canonical one (his c) of the official a)–c)).
    subset_part   TEXT,
    merged_at     TEXT    NOT NULL,
    PRIMARY KEY (canonical_id, merged_id)
);
CREATE INDEX problem_merges_merged_idx ON problem_merges (merged_id);

-- "Nem ugyanaz": a pair the teacher said is not a duplicate; never proposed again. Stored with a_id < b_id.
CREATE TABLE duplicate_dismissals (
    a_id         INTEGER NOT NULL REFERENCES problems(id) ON DELETE CASCADE,
    b_id         INTEGER NOT NULL REFERENCES problems(id) ON DELETE CASCADE,
    dismissed_at TEXT    NOT NULL,
    PRIMARY KEY (a_id, b_id),
    CHECK (a_id < b_id)
);
