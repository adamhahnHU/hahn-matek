-- Hahn-Matek schema: official scoring guides of Érettségi tasks (ADR-020). Number 0003 is used by a parallel track;
-- this file depends only on 0001–0002. Backward compatible: only adds nullable columns.

-- The javítási-értékelési útmutató of a task (JSON of `ScoringGuide`); authoritative for rendering when present.
ALTER TABLE problems ADD COLUMN scoring_guide TEXT;
-- Where the solution comes from.
ALTER TABLE problems ADD COLUMN solution_origin TEXT
    CHECK (solution_origin IS NULL OR solution_origin IN ('official','ai','teacher'));
-- The útmutató's general grading rules ("Fontos tudnivalók"), once per exam paper (Markdown-math).
ALTER TABLE sources ADD COLUMN grading_notes_md TEXT;
