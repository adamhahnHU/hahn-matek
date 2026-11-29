-- Hahn-Matek schema v2 (ADR-005 Addendum A): Érettségi as a first-class source kind.
-- Backward compatible: only adds columns, indexes and triggers. Do not edit after release; add 0003_*.sql instead.

-- Coarse scope for the Feladatbank scope switcher, backfilled from the finer teacher-facing category.
ALTER TABLE sources ADD COLUMN kind TEXT NOT NULL DEFAULT 'own'
    CHECK (kind IN ('textbook','erettsegi','own','worksheet'));
UPDATE sources SET kind = CASE category
    WHEN 'tankonyv'          THEN 'textbook'
    WHEN 'feladatgyujtemeny' THEN 'textbook'
    WHEN 'erettsegi'         THEN 'erettsegi'
    ELSE 'own'
END;

-- One Érettségi source = one exam paper (e.g. 'erettsegi-2011-majus-kozep').
ALTER TABLE sources ADD COLUMN exam_year INTEGER
    CHECK (exam_year IS NULL OR exam_year BETWEEN 1990 AND 2100);
ALTER TABLE sources ADD COLUMN exam_session TEXT
    CHECK (exam_session IS NULL OR exam_session IN ('majus','oktober','februar'));
ALTER TABLE sources ADD COLUMN exam_level TEXT
    CHECK (exam_level IS NULL OR exam_level IN ('kozep','emelt'));

ALTER TABLE problems ADD COLUMN exam_part TEXT
    CHECK (exam_part IS NULL OR exam_part IN ('I.','II.','II/A.','II/B.'));
ALTER TABLE problems ADD COLUMN exam_number INTEGER
    CHECK (exam_number IS NULL OR exam_number BETWEEN 1 AND 30);
ALTER TABLE problems ADD COLUMN official_points INTEGER
    CHECK (official_points IS NULL OR official_points >= 0);

-- Canonical paper order and instant Év / Időszak / Szint filtering.
CREATE INDEX problems_exam_idx ON problems (source_id, exam_number);
CREATE INDEX sources_kind_exam_idx ON sources (kind, exam_year, exam_session, exam_level);

-- The insert trigger now indexes tags too (rows restored with pre-existing tag links stay searchable).
DROP TRIGGER problems_fts_ai;
CREATE TRIGGER problems_fts_ai AFTER INSERT ON problems BEGIN
    INSERT INTO problems_fts (rowid, plain_text, temakor_al, chapter_hint, source_ref, source_title, tags)
    VALUES (new.id, new.plain_text, new.temakor_al, new.chapter_hint, new.source_ref,
            (SELECT title || ' ' || short_label FROM sources WHERE id = new.source_id),
            (SELECT coalesce(group_concat(t.name, ' '), '') FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
              WHERE pt.problem_id = new.id));
END;

-- Renaming a source re-indexes the denormalized source title of all its problems.
CREATE TRIGGER sources_fts_au AFTER UPDATE OF title, short_label ON sources BEGIN
    DELETE FROM problems_fts WHERE rowid IN (SELECT id FROM problems WHERE source_id = new.id);
    INSERT INTO problems_fts (rowid, plain_text, temakor_al, chapter_hint, source_ref, source_title, tags)
    SELECT p.id, p.plain_text, p.temakor_al, p.chapter_hint, p.source_ref,
           new.title || ' ' || new.short_label,
           (SELECT coalesce(group_concat(t.name, ' '), '') FROM problem_tags pt JOIN tags t ON t.id = pt.tag_id
             WHERE pt.problem_id = p.id)
    FROM problems p WHERE p.source_id = new.id;
END;
