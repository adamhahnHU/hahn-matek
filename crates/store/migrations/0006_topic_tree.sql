-- Hahn-Matek schema v6 (ADR-025): the teacher's topic tree (témakörfa).
-- Backward compatible: only adds tables and indexes. `problems.temakor_al` stays as the denormalized name of each
-- problem's primary node, so cards, FTS, packs and the composer keep working unchanged.
-- The tree itself (one root per NAT branch, the NAT subtopics as anchors) is seeded from Rust after migrating
-- (`hm_store::topics::ensure_seeded`), because the subtopic list lives in code. Do not edit after release.

CREATE TABLE topic_nodes (
    id          INTEGER PRIMARY KEY,
    -- NULL only for the five branch roots.
    parent_id   INTEGER REFERENCES topic_nodes(id) ON DELETE CASCADE,
    name        TEXT    NOT NULL CHECK (length(trim(name)) > 0),
    -- Inherited from the root; every node of a subtree has its root's branch.
    temakor_fo  TEXT    NOT NULL CHECK (temakor_fo IN (
                    'gondolkodasi_modszerek','szamelmelet_algebra','fuggvenyek_analizis',
                    'geometria','valoszinuseg_statisztika')),
    grade_hint  INTEGER CHECK (grade_hint IS NULL OR grade_hint BETWEEN 1 AND 12),
    sort        INTEGER NOT NULL DEFAULT 0,
    -- Roots: the branch code; NAT anchors: the subtopic name; custom nodes: NULL. Anchored nodes cannot be deleted.
    nat_anchor  TEXT
);
-- Sibling names are unique (case-insensitive); roots are unique per branch.
CREATE UNIQUE INDEX topic_nodes_sibling_name ON topic_nodes (coalesce(parent_id, 0), temakor_fo, lower(name));
CREATE INDEX topic_nodes_parent_idx ON topic_nodes (parent_id, sort);

CREATE TABLE problem_topics (
    problem_id  INTEGER NOT NULL REFERENCES problems(id) ON DELETE CASCADE,
    topic_id    INTEGER NOT NULL REFERENCES topic_nodes(id) ON DELETE CASCADE,
    -- 0 = primary node (its name is the problem's `temakor_al`).
    pos         INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (problem_id, topic_id)
);
CREATE INDEX problem_topics_topic_idx ON problem_topics (topic_id);

-- Undo journal of tree edits made on the "Témakörök" settings page (newest last; trimmed to 50 entries).
CREATE TABLE topic_undo (
    id          INTEGER PRIMARY KEY,
    action_json TEXT    NOT NULL,
    created_at  TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
