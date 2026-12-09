# ADR-025 — Topic tree (témakörfa)

Status: Accepted (2026-12-08). Extends ADR-005 (problem taxonomy: `temakor_fo`, `temakor_al`) and SPEC §3.2 (NAT 2020
subtopics). Track B.4 of the expansion plan.

## Context

A problem has one main branch (`temakor_fo`, fixed NAT 2020 enum) and one free-text subtopic (`temakor_al`, seeded
from `nat_subtopics`). The teacher organizes his material deeper and in his own words: *9. évfolyam › Halmazok,
logika › Intervallumok*, *Logikai szita*, *Sorozatok › Mértani sorozat*. The Word importer currently glues these
section headings to the end of the previous problem, which also produces most of the duplicate labels seen in the
corpus review. A tree would let him browse and filter the bank the way his folders are organized, and give imported
problems a place without manual tagging.

## Decision

### 1. Model (migration 0006 — 0005 went to ADR-024)
- `topic_nodes(id INTEGER PRIMARY KEY, parent_id INTEGER NULL REFERENCES topic_nodes(id), name TEXT NOT NULL,
  temakor_fo TEXT NOT NULL, grade_hint INTEGER NULL, sort INTEGER NOT NULL, nat_anchor TEXT NULL,
  UNIQUE(parent_id, name))`. Depth ≤ 5 (checked in `hm-store`).
- `problem_topics(problem_id, topic_id, PRIMARY KEY (problem_id, topic_id))`, both `ON DELETE CASCADE`. A problem can
  sit under several nodes.
- `temakor_al` stays and is kept equal to the name of the problem's **primary** (first-linked) leaf, so cards, FTS,
  packs, facets and the composer keep working unchanged. `temakor_fo` remains the fixed NAT branch; a node's
  `temakor_fo` is inherited by its descendants.

### 2. Seeding and anchoring
- On migration, the tree is seeded with one root per `TemakorFo` branch and the `nat_subtopics` list beneath it as
  **anchor** nodes (`nat_anchor` = the subtopic name). Existing problems are linked to the anchor matching their
  `temakor_al`; unmatched values become custom nodes under their branch. No problem loses its subtopic.
- Imported headings attach under the best anchor: an exact or synonym match first (bundled synonym table, e.g.
  "Logikai szita" → *Gondolkodási módszerek › Venn-ábrák*, "Mértani sorozat" → *Sorozatok*), then a normalized
  fuzzy match (accent-folded, stemmed lightly, threshold tuned on the corpus headings). An unknown heading becomes a
  custom node under the file's main topic. Every attachment is shown in the import review and can be changed there.

### 3. Importer headings
A paragraph is a heading when it is short (≤ 80 characters, no sentence-final punctuation, no maths), on its own, and
either bold/underlined, styled as a Word heading, or numbered with a roman numeral. The file name (e.g.
"1Halmazok, logika, százalékszámítás…") and folder name (e.g. "9.évfolyam") seed the path's top levels. Headings are
no longer appended to the previous problem. A bold or underlined line counts only when a problem (or another heading)
follows it, so emphasis inside a statement stays put. Worksheet titles (kind of paper, class code such as `10.B`,
group, year or date) are dropped and never become topics, in headings and in file names alike
(`docx_import::is_sheet_title`, added 2026-12-09). The collection becomes a source of category `feladatgyujtemeny`
("Saját összefoglaló feladatgyűjtemény"); `source_ref` = sheet + section + number.

### 4. UI
- Bank: a collapsible tree filter in the left pane, with problem counts per node, composable with the existing search,
  scope and facets. Selecting a node includes its descendants.
- Settings → "Témakörök": rename, move (drag-and-drop with a text-labelled "Áthelyezés…" alternative), merge two
  nodes, reorder, delete (only empty nodes, or with "a feladatok átkerülnek ide: …"). Every action has undo. Anchor
  nodes can be renamed but not deleted.
- Copy is Hungarian and jargon-free; the tree never shows ids or the word "node".

### 5. Packs and AI
- Pack v1 gains optional `topic_path: string[]` per problem (additive; schema updated). On import the path is
  resolved against the local tree (created when missing, under the same anchor rules).
- The AI composer's bank search tool gains an optional `topic_path` filter.

## Options considered

| Option | For | Against |
|---|---|---|
| **Tree table + link table, `temakor_al` kept as denormalized leaf** (chosen) | nothing existing changes; deep folders; several topics per problem | `temakor_al` must be kept in sync (one function in `hm-store`) |
| Tags with `/` paths ("Halmazok/Intervallumok") | no schema change | renames and moves touch every tagged problem; no ordering; fragile |
| Replace `temakor_al` with the tree | one source of truth | touches cards, FTS triggers, packs, composer, facets at once |

## Consequences
- His folder structure appears in the bank after import without manual tagging.
- Headings stop polluting problem statements, removing most duplicate labels from imports.
- A rename in the tree updates `temakor_al` of affected problems in one transaction (FTS triggers fire as today).
