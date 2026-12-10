# Plan — Figure engine expansion, érettségi-aware dedup, topic tree, text wrap, answer spaces

## Status (2026-12-10)

Done: Phase 0, Phase 1 (A.1–A.3), Phase 1B (B.1–B.3), Phase 2 (A.4, A.5), Phase 3 (A.6–A.8, A.10), A.9,
B.4 topic tree (migration 0006), Phase 5 Track C text wrap (block-level, ADR-026 §8) and Track D answer spaces v2
(ADR-027 implementation notes). All tracks of this plan are done. **Deferred leftovers of finished items are
tracked in [`BACKLOG.md`](BACKLOG.md); check it before planning new work.**


- Date: 2026-12-08 · Status: **Phase 0 in progress** (ADR-021…027 written) · Input: `docs/research/2026-12-08-teacher-word-corpus-gap-analysis.md`
- Goal: cover ~90 % of the teacher's usual tasks (the zip) with re-editable, print-clean figures and answer spaces,
  without changing anything that prints or imports correctly today.

The work is split into four tracks that can run in parallel after a shared foundation:

| Track | What | Main crates / dirs |
|---|---|---|
| **A — Figure engine** | 6 new diagram kinds + extensions of 4 existing ones, figure captions/rows | `hm-diagrams`, `hm-math-core` (stats), `apps/desktop/src/lib/diagrams` |
| **B — Bank metadata** | source codes → érettségi identity, completeness-aware dedup/merge, topic tree | `hm-store` (migration 0005), `hm-export::docx_import`, `hm-app`, bank UI |
| **C — Layout** | text wrap around figures/images, figure rows | `hm-math-core::doc`, `hm-export` (Typst + DOCX), Tiptap figure node |
| **D — Answer spaces** | figure blanks, fill-in tables, choice/I-H grids, answer keys | `hm-store::model`, `hm-export::answer`, `AnswerSpacePicker` |

---

## 0. Ground rules: how we keep everything that works today working

These apply to every phase. Each one is enforced by a test, not by convention.

1. **Additive-only data contracts.** `DiagramSpec`, `Figure`, `AnswerSpace` and the document `Block` set only gain
   variants and fields. New fields are `#[serde(default, skip_serializing_if = …)]` + `#[ts(optional)]`. No
   field is renamed, retyped or removed. Old JSON in SQLite, packs, drafts and AI logs must load unchanged.
2. **Golden lock for existing output.** The 42 `insta` snapshots of the five current kinds and the export gate
   fixtures must stay byte-identical. A change to old output needs a dedicated, reviewed commit ("golden update")
   that is never mixed with feature work. A new **legacy corpus test** loads every spec JSON shape ever produced
   (seed packs, test fixtures, plus a frozen dump `crates/diagrams/tests/legacy/*.json`) and asserts that it
   deserializes, renders, and matches its stored SVG hash.
3. **One SVG contract for all kinds.** Same rules as today (`svg.rs` header, `.claude/rules/math-core.md`): B&W +
   one grid grey, explicit strokes, no CSS/opacity/`<pattern>` (hatching = clipped lines, as in `venn.rs`),
   bounded `viewBox`, Libertinus text, Hungarian numbers. A shared **SVG lint** (a test helper that parses with
   `roxmltree`) runs over every snapshot of every kind, so new kinds cannot drift. Exports need no per-kind code:
   Typst embeds the SVG, DOCX rasterizes it with resvg plus an `svgBlip`. This chokepoint is kept on purpose.
4. **Never panic, bounded work.** Every kind has a `validate()` that returns a typed `DiagramError` with a stable
   code and a Hungarian `hu.ts` text. It enforces hard limits (vertices, objects, data points, ticks). A proptest per
   kind checks that "any deserializable spec either renders or returns an error, never panics, and finishes in
   < 50 ms".
5. **Determinism.** Same spec → same bytes (coordinates rounded to 2 decimals; graph auto-layout uses a fixed seed).
   Required for snapshots, content hashes and dedup.
6. **The IPC surface stays as it is.** `render_diagram`, `venn_regions` and `default_diagram` keep their signatures;
   new kinds are just new `kind` values. One new generic command, `diagram_hit_regions`, generalizes
   `venn_regions` for click-to-edit overlays. `venn_regions` stays as an alias.
7. **AI contract is versioned.** The variant pipeline already round-trips spec JSON through the model and
   re-validates it with `hm_diagrams::render` (`pipeline.rs`). New kinds are added to the prompt schema
   description one at a time, each with a deterministic consistency check (see A.9). Until a kind has its check, AI
   variants treat it as a **static figure**: they keep it unchanged and show the existing "Az ábra adatai nem
   frissültek" notice.
8. **Packs stay v1.** Additive optional fields only (`docs/schemas/hahnpack-v1.schema.json`). An older app that meets
   an unknown diagram kind already rejects that one line with a clear warning (existing `pack.rs` behaviour, kept and
   tested).
9. **Migrations:** one new file, `crates/store/migrations/0005_figures_bank_meta.sql`, additive columns and tables
   only. No pre-migration backup exists today, so 0005 also adds one: copy the database file to
   `hahn-matek.db.bak-v4` before migrating, kept until the next successful start. Plus a test that opens a v4
   database copy.
10. **Feature completeness per kind** ("definition of done", checked by the reviewer subagent after each
    milestone, per CLAUDE.md): spec + `validate` + renderer + snapshots + SVG lint + proptest + Studio form + mock
    sample + hu copy + AI schema/check (or explicit static status) + export-gate fixture + alt text + ts-rs bindings.

---

## 1. Foundation (Phase 0, no visible change)

Work that every track builds on. It ships behind the golden lock, so it cannot change today's output.

### 1.1 ADRs to write first (before code, per CLAUDE.md)

| ADR | Decision it records |
|---|---|
| **ADR-021** Figure engine v2 | New kinds, shared primitives, physical sizing, hit regions, limits, mock strategy, AI static/dynamic status |
| **ADR-022** Statistics & chart conventions | Hungarian quartile definition (the one the érettségi scoring guides use), rounding, pie angle labels, hatching set |
| **ADR-023** Geometry construction scene | Object model, construction DAG (no general constraint solver), presets, editing UX |
| **ADR-024** Érettségi paper identity & dedup/merge | Paper registry, source-code grammar, exam key, completeness score, merge semantics, undo |
| **ADR-025** Topic tree | `topic_nodes` table, mapping from headings, NAT 2020 anchoring, pack `topic_path` |
| **ADR-026** Text wrap around figures | Semantics, Typst technique (spike result), DOCX anchors, editor rendering, limits |
| **ADR-027** Answer spaces v2 | Figure blanks, fill-in tables, choice/I-H grids, answer-key rendering |

### 1.2 Shared drawing primitives (`hm-diagrams/src/draw.rs`, `svg.rs`)

The trapezoid, circle and graph figures in his sheets look clean because of a few repeated elements. Build them once:

- arrowheads (vectors, axes, directed edges): filled triangle with explicit stroke;
- **dimension marks**: brace (`⏟ 30` under a side), dimension line with end ticks, label placed at the midpoint;
- equal-length ticks (exists) and parallel marks (arrows on segments);
- angle arcs with 1–3 arcs, right-angle mark (exists), angle label placement on the bisector;
- **hatch fills** for arbitrary polygons, circles and sectors (generalize `venn.rs` clip + line hatch). Patterns:
  diagonal, cross, horizontal, dotted, solid black and white. This gives a **B&W palette of 6 fills** for chart
  series and shaded regions;
- **label placement with collision avoidance**: candidate positions around an anchor, scored against already placed
  labels, strokes and the viewBox; deterministic tie-break;
- **richer label typesetting** (`svg.rs` spans): today it handles italic variables and sub/superscripts. Add vector
  arrows over letters (`\vec a`, `\overrightarrow{AB}`), overline, simple fractions (`3/4` stacked), degree sign,
  `√` with vinculum. Labels stay in **canonical LaTeX** in specs and are converted through `hm-math-core` (one
  normalizer, INV-02), never through ad-hoc parsing in the UI.

### 1.3 Physical sizing (fixes small figures with tiny labels)

Today labels scale with the figure's print width: a 45 mm figure prints 15 px labels at roughly 6 pt. Add
`RenderOpts { print_width_mm: Option<f64> }` and `render_with(spec, opts)`. When a width is given, font size,
stroke widths and dot radii are computed so they print at constant physical size (labels ≈ 10 pt, main stroke
≈ 0.45 mm). `render(spec)` stays exactly as today (golden lock). New kinds use physical sizing from day one. The five
old kinds opt in per kind, each in its own reviewed "golden update" commit with before/after PDFs. Exporters already
know the width (`content.rs` resolves `width_mm`), so they pass it through.

### 1.4 Hit regions (generic click-to-edit)

`diagram_hit_regions(spec) → [{id, kind, path}]` generalizes `venn_regions`. It is used for: clicking a chart bar to
edit its value, a graph vertex to rename or drag it, a geometry point to drag it, a Venn region to shade it, a label
to edit or blank it (existing `blank_labels`). One overlay component (`Preview.svelte`) serves every kind.

### 1.5 Studio shell and demo mode

- The 5-tab strip will not scale to 11 kinds. Replace it with a **"Milyen ábrát készítesz?" gallery** grouped as
  *Függvények és koordináta-rendszer · Síkgeometria · Testek · Halmazok és számegyenes · Statisztika · Gráfok ·
  Valószínűség*. Each tile has a small sample picture and a Hungarian name. Recently used kinds go first, and
  presets (e.g. "Trapéz magassággal") are searchable. Inside a kind the existing layout stays: form on the left,
  live print preview on the right.
- The forms are standalone Svelte components with a stable `{spec, onChange}` props API. That way the **UI redesign
  now in progress** can re-skin them without touching their logic. Copy goes in
  `i18n/parts/diagrams.ts`; tokens only.
- **Demo mode without the backend:** the TypeScript mock renderers (`diagrams/mock/*.ts`) are not extended to new
  kinds. That would duplicate thousands of lines and drift. Instead `cargo test` writes
  `diagrams/mock/samples/<kind>.svg` (default spec and every preset), the same way ts-rs writes bindings.
  `verify.sh` fails if they are stale. In demo mode the form edits the spec and the preview shows the sample with a
  "Bemutató mód" badge. The five old kinds keep their existing mocks.

---

## 2. Track A — Figure engine

The kinds are ordered by how often they appear in the corpus (hit counts from the gap analysis). For each kind:
spec sketch, renderer notes, Studio UX, AI and verification, and the corpus figures it must reproduce.

### A.1 Statistical charts — new kind `chart` (Phase 1, highest exam value)

Spec sketch:
```
ChartSpec {
  chart: bar | grouped_bar | histogram | pie | line | scatter | box_plot,
  data: ChartData,            // categories + 1–3 series, or a raw data list (box plot, histogram)
  x_title?, y_title?,         // "pontszám", "gyakoriság", "Eladott cukor (kg)"
  y_min?, y_max?, y_step?,    // auto when omitted (nice-number scale starting at 0 for bars)
  value_labels: bool,         // numbers on bars / sectors
  pie_show: percent | angle | value | none,
  fills: [Fill; ≤3],          // from the B&W palette, series 1/2/3
  legend: bool,
  blank: none | axes_only | values_hidden   // student-draws variants
}
```
- Box plot: five-number summary from a raw list or given directly. Quartiles come from a new
  `hm_math_core::stats` module (mean, median, mode(s), quartiles, range, IQR, population SD, frequency table) that
  follows the érettségi convention (ADR-022). The verifier reuses the same module, so a chart and the solution can
  never disagree.
- Pie: sectors clockwise from 12 o'clock, labels outside with leader lines when the sector is small, sum check.
- Studio: a small **data grid** (rows = categories, columns = series) is the main input. "Adatok a feladatból"
  pre-fills it from a table in the problem text. A chart-type switcher keeps the data.
- AI: **dynamic**. The variant model returns new data, and the check recomputes that numbers quoted in the text
  (frequencies, percentages, quartiles) match the chart data (`verify::checks` channel).
- Corpus targets: kördiagram (9. Statisztika `image2`), grouped bar of two groups (`1405/17` kávé), scatter of sugar
  sales (9. Arányosság `image4`), box plot answer template (2024 október 15.), frequency tables → bar.

### A.2 Graph theory — new kind `graph` (Phase 1; 155 hits in 53 files)

```
GraphSpec {
  vertices: [{id, label, pos?: (x,y)}],      // ≤ 20
  edges: [{a, b, label?, directed: bool, style: solid | dashed | bold}],   // ≤ 60, loops & multi-edges allowed (definitions)
  layout: circle | grid | manual | auto,      // auto = deterministic force layout, fixed seed
  vertex_style: dot | ring_label,             // ring_label = letter inside a circle
  show_degrees: bool,
  blank: none | vertices_only
}
```
- Studio: click two vertices to add or remove an edge; drag vertices (manual layout); "Teljes gráf (n)",
  "Kör (n)", "Fokszámsorozatból" presets. The last one builds a graph from a degree sequence (Havel–Hakimi) or
  explains in Hungarian why none exists — it is a teaching aid in its own right.
- AI: dynamic (vertex count, degrees). The check recomputes degrees and edge counts against the text.
- Corpus targets: 11. Valszám `image1` (A–G graph), 10. Gráfelmélet exam items, "öt falu" map (vertices at given
  positions, 2 of 4 edges drawn).

### A.3 Coordinate system extensions — existing kind `coordinate` (Phase 1; plotted in 93 hits)

All fields are additive with defaults. Old specs render byte-identically.

- `functions`: raise the limit from 3 to 6; distinguish them by dash pattern and in-line labels, not colour.
- `FunctionPlot.domain?: {from: Endpoint, to: Endpoint}`: a restricted domain with **filled or empty endpoint dots**
  (`[4; 8[ → ℝ`).
- New families: `piecewise { pieces: [{family, domain}] }`; `through_points { points, smooth: bool }`. The second is
  for the "read the rule off the graph" tasks with arbitrary curves (monotone cubic interpolation, so no fake
  extrema between points).
- New objects: `lines` (`ax + by = c`, incl. vertical), `segments`, `polygons` (optional hatch), `circles`
  (centre, radius), `vectors` (arrow from point to point or from origin), `halfplanes` (hatched side of a line;
  later phase).
- Axes: custom titles (`idő (perc)`, `út (m)`), independent step per axis (x by 5, y by 100), unit length per axis.
  Option to hide the negative quadrant for word problems (9. Arányosság `image2`).
- AI: dynamic for families with parameters (existing), static for `through_points` until checked.
- Corpus targets: 9. Lineáris `image2` (5 lines a–e), 9. Függvénytranszformációk `image6`–`image8` (piecewise,
  abs, sqrt, up to 6 graphs), `image10`/`image12` (curves through points), 11. Koordinátageometria lines and circles.

### A.4 Plane geometry construction scene — new kind `geometry` (Phase 2, largest single item)

His geometry sheets (10. Geometria, Síkbeli számítások, Hasonlóság, Kör részei, érettségi geometry tasks) need free
compositions that the triangle and quadrilateral templates cannot make.

```
GeometrySpec {
  points: [{id, label, def}],      // def = free(x,y) | midpoint(a,b) | on_segment(a,b,t) | on_circle(c,angle)
                                   //     | intersection(obj1,obj2,which) | foot(p, line) | rotate(p, center, deg)
                                   //     | regular_polygon_vertex(center, r, n, k)
  objects: [segment | ray | line | polygon | circle | arc | sector | vector | angle_mark | right_angle
            | equal_ticks | parallel_marks | dimension(brace|arrow, label) | label | hatch(region)],
  style per object: main | thin | dashed | hidden,
  schematic: bool                  // "nem méretarányos" note, allowed when labels contradict geometry
}
```
- **No general constraint solver.** Points are a construction DAG evaluated in order: deterministic, and simple to
  validate (cycle → error). Moving a free point updates every dependent point, as in GeoGebra, at a fraction of
  the complexity.
- **Presets** produce ordinary editable scenes: trapezoid with altitude and diagonal; isosceles trapezoid with angle
  arcs; circle with inscribed quadrilateral and diameter; tangent from an external point with radius and right angle;
  regular n-gon with diagonals; triangle cut by a parallel (similar triangles); house shape (square + triangle);
  parallelogram/rhombus with diagonals; map sketch (points + bearings + distances).
- The existing `triangle` and `shape` (2D) kinds stay as they are. They get a one-way "Szabad szerkesztésként
  folytatom" button that converts them to a `geometry` scene.
- Studio UX: canvas with snap-to-grid (dragging free points), a side list of objects with Hungarian names and
  eye/trash icons, and a toolbar of the 10 most used tools with **text labels** (SPEC §7.2: no icon-only mystery
  buttons). Every label is editable in place and can be turned into a student blank (`blank_labels`, as today).
- AI: dynamic only for labels and dimensions (numbers on the figure). Geometry stays schematic unless the preset
  is metric (e.g. regular n-gon). The check compares label numbers with the text.
- Corpus targets: 10. Geometria `image1`–`image12` (all 12), Síkbeli `image4`/`image6`/`image7`/`image8`,
  11. Vektorok `image57` (hexagon with vectors a, b).

### A.5 Vectors in figures (Phase 2, part of A.3/A.4)

The `vector` object (arrow, label with arrow over it) in both `coordinate` and `geometry`. Presets: "Négyzet
vektorokkal", "Szabályos hatszög vektorokkal", "Paralelogramma-szabály", "Háromszög-szabály". 91 hits in his own
sheets.

### A.6 Solids extension — existing kind `shape` (Phase 3; 385 hits)

Additive `ShapeKind` values: triangular / hexagonal / regular n-sided prism, regular n-sided pyramid,
tetrahedron, **corner tetrahedron** (three right angles at a vertex), truncated cone, truncated pyramid, hemisphere.
New options: an inscribed sphere in a cone or cube; a highlighted **plane section** (triangle or rectangle through
chosen edge points, hatched); space diagonal and face diagonals; angle between an edge and a face. A separate small
kind `revolution` rotates a 2D profile (rectangle, right triangle, trapezoid) around an axis and shows the solid
with dashed hidden contours — this covers the "forgástest" tasks. Nets (`kocka hálója`) are a stretch goal.

Corpus targets: 8. Térgeometria `image3` (corner tetrahedron), `image11` (sphere in cone), packing circles in a
rectangle (via `geometry`), érettségi tank (cylinder + cone composite → `revolution` profile).

### A.7 Venn and number line extensions (Phase 3)

- Venn (additive): `layout: standard | nested(child, parent) | disjoint`; boxed set names; free text in regions
  (exists) with automatic font shrink; universe label defaults unchanged (`H`), and `U` is offered in the form.
- Number line: up to 4 intervals stacked in rows over a shared axis (for union, intersection and difference
  tasks); single marked points; `blank: axis_only`.
- Corpus targets: 9. Halmazok `image12` (C ⊂ A with numbers), `image4` (A in universe), the interval three-form
  table (number lines inside table cells, via D.2).

### A.8 Probability tree — new kind `tree` (Phase 3)

Levels × branches with probability labels on edges and outcome labels at the leaves; optional "product" column.
Left-to-right or top-down. The dice outcome grid is not a figure: an editor action, "Két kocka kimenetei
táblázat", inserts a normal table (reuses `Block::Table`).

### A.9 AI variant consistency checks (cross-cutting)

Each dynamic kind gets a pure checker in `hm-math-core::verify` (no model heuristics, per math-core rules). It
compares the numbers in the new problem text with the numbers in the new spec: chart data and the quoted statistics;
graph degrees and edge counts; coordinate points and lines against the equations in the text; labels on geometry
figures against the stated lengths. A failure gives the existing amber state with a precise `FailReason`. Prompts
(`hm-ai/src/prompts.rs`) get one compact schema block per kind, added in the same PR as its checker.

### A.10 Figure captions and figure rows (Phase 3; needs a small doc-model addition, shared with Track C)

- `figure` node gets an optional `caption` (inline content: text + math), printed under the figure (érettségi
  "1. ábra" style, or "A ∪ B").
- New block `figureRow { items: [{ref, caption?}], gap }` holds 2–6 small figures side by side, each with its own
  caption, wrapping to a second row when too wide. It covers the "shade A ∪ B, A ∩ B, A \ B, B \ A, Ā" row and
  multiple-choice graph options A–D. It touches `hm_math_core::doc` (typed `Block`, plain-text extraction, figure
  refs, markdown round-trip for packs and AI), Typst (`grid`), DOCX (a borderless table), and a Tiptap node.

---

## 3. Track B — Bank metadata: source codes, dedup, topic tree

### B.1 Érettségi paper registry (fixes a real collision)

There were **three** középszint papers in May 2005 (10th, 28th, 29th), plus foreign-language (*id*) papers and
samples (*minta*). Today's slug `erettsegi-2005-majus-kozep` cannot tell them apart.

- Migration 0005: `sources.exam_variant TEXT NULL` (`fo` | `id` | `potlo` | `minta`), `sources.exam_date TEXT NULL`
  (ISO day), `sources.exam_variant_no INTEGER NULL` (minta 1/2/3). Existing slugs keep working: the main paper of a
  session keeps `erettsegi-YYYY-session-level`; others get a suffix (`-id`, `-0528`, `-minta1`).
  `hm-app::erettsegi::source_id` gains the suffix rule (and its tests); ADR-020 packs already written stay valid.
- A bundled read-only **paper registry** (`crates/store/data/erettsegi_papers.json`): every középszint and
  emelt paper 2005–2026 with date, session, variant and number of problems. It is used to resolve codes, offer
  dropdowns, and show "this paper is not in your bank yet".

### B.2 Source-code grammar (`hm-store::exam_ref`, pure, heavily unit-tested)

Parses his label prefix `N/CODE/k` (plus spacing and typo variants seen in the corpus: `4/33/1310/ 8.)`, `15/101019/16.`):

| CODE | Meaning | Example |
|---|---|---|
| `YYMMDD` | exact date → a specific paper | `050528` = 2005. május 28. |
| `YYMM` | year + month → main paper of the session | `0610` = 2006. október, `1505` = 2015. május |
| `YYM<n>` / `YYMn` | sample paper n | `04M1`, `17M3` |
| `YYM` | ambiguous (May main paper vs. sample) → candidates, teacher confirms | `24M` |

The output is `ExamRef { paper candidates with confidence, problem number k, sub-part? }`. The importer
(`docx_import`) recognizes the coded label as a **problem start**. This fixes the P0 drop in the gap analysis
(13 lost problems in *Sorozatok*, *Statisztika* collapsing to 2). The code is removed from the visible label and
stored as `source_ref` / `exam_number` on the staged problem, with the paper suggestion attached (`StagedProblem`
gains an optional `exam_ref`, additive in ts-rs).

### B.3 Dedup and merge: "keep the fuller one, with the official solution"

**Finding duplicates** (in `hm-store`, one function used by Word import staging, pack import, ADR-020 érettségi
import and a manual "Duplikátumok keresése" action):

1. **Exam key match**: same paper + same `exam_number` (+ sub-part). Strongest signal; this is what the source codes
   enable.
2. **Content hash match** (exists): identical after normalization.
3. **Near match**: normalized token shingles (Jaccard ≥ 0.8) **and** an equal multiset of numbers in the statement.
   Numbers matter most in maths; a retyped problem with the same numbers is the same problem. Candidates come from
   FTS5 first, so it stays fast on a 10 000-problem bank.

**Completeness score** (deterministic, shown to the teacher as reasons, not as a number):
official scoring guide (ADR-020) ≫ official solution origin > any `solution_doc` > more sub-parts (his copy often
has only *c)* of a 3-part problem) > parametric figures > raster figures > official points > longer statement.

**Merge semantics (never lose data, always reversible):**
- The fuller record is **kept** (canonical). From the other it absorbs tags, `chapter_hint`, topic links, teacher
  notes, and figures the kept one lacks (offered, not forced).
- The other record is **not deleted**. It gets `merged_into = <id>` (new nullable column) and disappears from the bank
  list. A "Összevont változatok" section on the canonical problem shows it and can split it back out (undo).
- Worksheets are unaffected: sheet items are snapshots with `origin_problem_id`. Links to a merged id are resolved
  through `merged_into`, so "open in bank" still works.
- **Subset case**: his copy is sub-part *c)* only, and the official problem has *a)–c)*. The official one is kept and
  his copy is recorded as a "részlet" (subset) of it. When he adds the official problem to a sheet, the editor
  offers "Csak a c) rész" (sub-part selection on the sheet item; reuses the ADR-019 part indexing).
- **Automatic** only for exam key + content hash both matching. Everything else goes to a review list with a
  **side-by-side comparison** (statement, solution, figures, points, why one is fuller) and three choices:
  *Összevonás (a teljesebb marad)* / *Mindkettő marad* / *Nem ugyanaz*. "Nem ugyanaz" is remembered as a pair, so it
  is never asked again.
- **Both directions.** He imports his Word sheet first and the official paper later: the official import merges
  his copies into the official problems. In the reverse order, his staged copies are flagged at staging time with
  "Ez már megvan a bankban hivatalos megoldással — a teljesebbet tartjuk meg".

### B.4 Topic tree

- Migration 0005: `topic_nodes(id, parent_id, name, temakor_fo, grade_hint, sort, nat_anchor)` and
  `problem_topics(problem_id, topic_id)`. `temakor_al` stays as the denormalized leaf name (cards, FTS, packs,
  composer keep working unchanged).
- The tree is seeded from the existing NAT 2020 subtopic list (`nat_subtopics`) as anchors. Imported headings attach
  under the best anchor (synonym table + fuzzy match: "Logikai szita" → *Halmazok › Halmazok számossága*). An
  unknown heading becomes a custom node under the file's main topic.
- **Importer:** headings are detected (short bold or underlined lines, roman-numbered titles, the file name
  "1Halmazok, logika, …") and become a path like *9. évf › Halmazok › Intervallumok*. They are no longer glued to
  the previous problem, which also explains away most duplicate labels. His collection becomes a Source
  ("Saját összefoglaló feladatgyűjtemény", `feladatgyujtemeny`), with `source_ref` = sheet + section + number.
- Bank UI: a collapsible tree filter in the left pane, with counts per node, composable with search and scope.
  Settings has a "Témakörök" page to rename, move, merge and reorder nodes (drag-and-drop, Hungarian copy, undo).
- Packs: optional `topic_path: string[]` (additive). The AI composer gains a `topic_path` filter argument for its
  search tool.

---

## 4. Track C — Wrapping text around figures and images (UX-first)

### C.1 What the teacher gets

- In the figure toolbar, alignment becomes **Balra · Középre · Jobbra**, and for left/right one extra toggle:
  **"Szöveg körbefuttatása"**. The most common case has a one-click preset: **"Ábra jobbra, szöveg mellette"**.
  This is the standard érettségi layout: figure right, statement and sub-parts left.
- Dragging a figure to the left or right edge of the text shows a ghost of the wrapped layout and snaps into wrap
  mode; dragging it back to the middle unwraps it.
- Guard-rails instead of surprises:
  - the text column never goes below 60 mm; if it would, the toolbar suggests "Kisebb ábra (55 mm)";
  - wrapping never crosses the task boundary or answer spaces (they always start below the figure);
  - inside two-column sheets, wrapping stays within the column.
- The same option exists for uploaded images (they are `figure` nodes too) and for `figureRow` (only as a whole).
- Importer: Word images anchored with square or tight wrap, and "text | figure" layout tables (very common in his
  sheets), become `figure(align: right, wrap: true)`.

### C.2 Data model

`figure` attrs: `align` (exists) + **`wrap: bool`** (default false), `Block::Figure { …, wrap }` with
`#[serde(default)]`. A wrapped figure applies to the blocks that follow it within the same task. No other model
change. Old documents are untouched (wrap = false prints exactly as today).

### C.3 Rendering: the design trick, and how we keep editor = PDF = Word

The hard part is that Typst 0.15 has no text wrap: `place(float: true)` only floats to the top or bottom. Two
techniques; the ADR-026 spike picks one:

- **Option 1 — true line-level wrap in Typst.** Vendor the MIT-licensed Typst text-threading package (*meander*)
  into our embedded Typst World (`world.rs` serves it from memory; offline, no package download, INV-04). It splits
  the following paragraphs line by line into the narrow column beside the figure and the full-width area below.
  Editor: CSS `float` + `shape-margin` gives the same line-level behaviour. Word: `wp:anchor` with `wrapSquare`.
  All three match in kind. Line breaks differ slightly because of fonts, which is acceptable: the PDF preview is
  the reference.
- **Option 2 — block-level wrap (fallback, fully in-house).** A greedy algorithm: blocks go beside the figure while
  their cumulative height is below the figure height; the rest goes full width below. Typst does this with
  `context` + `measure` in a template function (`hm-wrap`). The editor runs **the same algorithm in TypeScript**
  over measured DOM heights, so the editor shows exactly what will print. Shared JSON test vectors are run in
  both Rust (via the Typst output) and Vitest. Word still uses a native square-wrap anchor.

Spike exit criteria: Option 1 renders the 10 wrap fixtures (built from érettségi layouts in the corpus) correctly
with lists, inline math and page breaks, with no measurable export slowdown (< 10 %). Otherwise Option 2 ships.

Edge cases handled in both options: a figure taller than the remaining page moves with its text to the next page
(`keep together` of the wrap region); a wrapped figure at the end of a task behaves like a non-wrapped one; the
solution sheet keeps the same layout.

---

## 5. Track D — Answer spaces v2

Answer spaces live on the sheet item (`AnswerBlock { part, space }`, ADR-019). The extension is additive
`AnswerSpace` variants, all resolved, clamped and rendered in `hm-export::answer` for both Typst and DOCX.

| New answer space | What it prints | Answer key (solution sheet) | Corpus source |
|---|---|---|---|
| `Figure { spec, solution_spec? }` | any diagram as a work area: blank Venn (2/3/nested), number line axis only, graph vertices only, chart axes, coordinate grid with custom axis titles, blank geometry outline | `solution_spec` rendered filled in (shaded Venn, drawn interval, graph edges) | 9. Halmazok Venn rows, intervals, gráf "rajzolja meg", 2024 okt box plot axis |
| `Table { rows, cols, cells: [given \| blank], solution? }` | general fill-in table (generalizes `ValueTable`, which stays) with given cells, blank cells, a header row/column, merged headers | filled cells | triangle solving a, b, c, α, β, γ; three forms of an interval; normal form ↔ place value; classification table (egyenes / fordított / egyik sem) |
| `BoxPlotTemplate { axis }` | the official template: minimum / alsó kvartilis / medián / felső kvartilis / maximum row + scaled axis | filled values + drawn box | 2024 október 15. d) |
| `Choice { label }` | "A helyes válasz betűjele: ☐" (érettségi style box) | the letter | multiple choice in Part I |
| `TrueFalse { count }` | the I/H grid for statements A, B, C, … (circle the answer) | marked grid | "igaz vagy hamis" (96 hits) |

UX: `AnswerSpacePicker` gets a second row of tiles: *Ábra · Táblázat · Doboz-ábra · Betűjel · Igaz/Hamis*.
- **Ábra** opens the Diagram Studio in "kitöltendő" mode: blank presets per kind, and "Megoldás rajza" for the key.
- **Táblázat** is a WYSIWYG grid like the existing value-table editor: click cells to toggle *adott / kitöltendő*,
  type the key into blank cells.
- Size presets and direct manipulation on the paper preview, as for current spaces.

The answer key is new for structured spaces: solution sheets today never print answer spaces (ADR-019). The rule
becomes "solution sheets print the **filled** version of structured spaces (`Figure`, `Table`, `BoxPlotTemplate`,
`Choice`, `TrueFalse`) when a key exists, and nothing otherwise". The existing spaces keep their current behaviour.

AI variants: answer-space keys are recomputed by the same deterministic checkers (table cells from stats or
trigonometry; `solution_spec` re-derived from the new numbers where the kind supports it), otherwise flagged amber.

---

## 6. Phasing, dependencies, parallel work

```
Phase 0  Foundation (ADRs, primitives, physical sizing, hit regions, Studio gallery shell, mock samples, lints)
   ├── Phase 1  A.1 charts + stats · A.2 graphs · A.3 coordinate ext.        ┐
   ├── Phase 1B B.1 paper registry · B.2 source codes · B.3 dedup/merge      │ parallel
   ├── Phase 2  A.4 geometry scene · A.5 vectors                             │
   ├── Phase 2B B.4 topic tree (importer headings + tree UI)                 │
   ├── Phase 3  A.6 solids · A.7 Venn/number line · A.8 tree · A.10 captions/rows
   ├── Phase 4  D answer spaces v2 (needs Phase 1 kinds for blanks/keys)
   └── Phase 5  C text wrap (spike runs in Phase 0; ships after A.10 shares the doc-model change)
```

Parallelization (CLAUDE.md: parallel subagents on decoupled modules, a fresh reviewer after each milestone):
- the `hm-diagrams` kind modules are independent files (`chart.rs`, `graph.rs`, `geometry.rs`, …), one subagent each
  once Phase 0 primitives are merged;
- `hm-math-core::stats` + checkers; `hm-store` migration + dedup; `docx_import` source codes and headings;
  Studio forms. Each has a clear contract, so they can run side by side;
- Shared files with merge risk (`spec.rs` enum, `lib.rs` dispatch, `hu.ts`, `KINDS` list, migration 0005) are owned by
  one integrator per phase.

Rough size (focused sessions): Phase 0 ≈ 3, Phase 1 ≈ 4, 1B ≈ 3, Phase 2 ≈ 4, 2B ≈ 2, Phase 3 ≈ 4, Phase 4 ≈ 3,
Phase 5 ≈ 2–3.

## 7. Verification

- **Per kind:** snapshots (default, every preset, every blank mode, edge cases), SVG lint, proptest
  (no panic, < 50 ms), validate-error tests, AI checker tests with fabricated model output, alt-text tests.
- **Export gates** (`crates/export/tests/export_gates.rs`): one fixture sheet per phase containing every new kind,
  caption, figure row, wrapped figure and answer space. It produces PDF + DOCX; the DOCX is re-imported to check
  that figures survive, and PDF text is extracted to check labels.
- **Golden lock + legacy corpus test** on every PR (§0.2).
- **Corpus acceptance ("can we redraw his figures?")**: a checklist of ~45 concrete figures from the zip (file +
  image ids listed per kind above). Each one is rebuilt as a spec, its snapshot is reviewed side by side with the
  original, and it is kept as a regression fixture. **Target: ≥ 90 % of the non-photo figures in his topic sheets
  and the 2015–2025 papers.**
- **Dedup acceptance:** import his 9th-grade and 12th-grade sheets plus the 2005–2025 papers in both orders. Expected:
  every coded problem resolves to the right paper (ambiguous `24M` asks), the official version is kept each time,
  no problem is lost (counts before and after), and every merge can be undone.
- **UI:** Playwright screenshots of the gallery, each form, wrap mode (editor vs. PDF page side by side) and the
  merge review, at 1366×768 (SPEC §1.3 laptop) for the §10.3 visual gate. Hungarian-only copy check.
- `scripts/verify.sh fast` stays green at every commit; `full` at the end of each phase.

## 8. Risks and mitigations

| Risk | Mitigation |
|---|---|
| The geometry scene grows into a GeoGebra clone | Construction DAG only, a fixed object list, presets first; a free-form "anything" tool is out of scope |
| Changing old figures' look (physical sizing) upsets existing sheets | Off for old kinds by default; per-kind opt-in with before/after review |
| Typst wrap technique too slow or fragile | Spike first; Option 2 (in-house, block-level) is the guaranteed fallback |
| Dedup merges two different problems | Automatic only on exam key + hash; reviewed otherwise; "Nem ugyanaz" memory; undo via `merged_into` |
| Ambiguous source codes | Candidates with confidence; the teacher confirms; never silent |
| AI returns inconsistent figures for new kinds | Static until a checker exists; amber state, never a silent pass |
| The UI redesign collides with new forms | Forms as standalone components with stable props; tokens only; coordinate on the gallery shell |
| Studio complexity overwhelms the teacher | Presets first ("Trapéz magassággal"), progressive disclosure (advanced options folded), text-labelled tools, live print preview always visible |

## 9. Explicitly not in this plan

The P0/P1 importer fixes not listed here (tables, inline sub-parts, plain-text math, native Word drawings),
multiple-choice and true/false as **content** blocks (only their answer spaces are here), and inline fill-in blanks
in text. They are tracked in the gap analysis. The source-code and heading parts of the importer **are** included,
because dedup and the topic tree depend on them. The "no silent drop" warning for native Word drawings shipped on 2026-12-08 (ADR-012 note).
