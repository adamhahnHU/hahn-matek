# ADR-021 — Figure engine v2: more kinds without changing the old ones

Status: Accepted (2026-12-08). Extends `hm-diagrams` (parametric SVG builders, ADR-001) and the AI figure rules of ADR-007/ADR-017. Plan:
`docs/plans/2026-12-08-figure-engine-expansion-plan.md` (Track A, §0 ground rules, §1 foundation).

## Context

The teacher corpus review (`docs/research/2026-12-08-teacher-word-corpus-gap-analysis.md`) found the figures he
uses most that the Diagram Studio cannot draw: statistical charts, graphs (graph theory), free plane-geometry
compositions, vectors, more solids, probability trees, and richer coordinate systems (more functions, restricted
domains, lines/circles/polygons, axis titles). Today `DiagramSpec` has five kinds (`coordinate`, `triangle`,
`shape`, `venn`, `number_line`) and 42 `insta` snapshots. Saved figures live as spec JSON in problems, sheets, packs,
drafts and AI logs, and they print through one chokepoint: an SVG string that Typst embeds and DOCX rasterizes.

The expansion roughly doubles the engine. The main risk is not the new kinds but **changing what already prints**.

## Decision

### 1. Additive contracts only
- `DiagramSpec` (`#[serde(tag = "kind")]`) gains new variants: `chart`, `graph`, `geometry`, `tree`, `revolution`.
  Existing variants gain only optional fields with `#[serde(default, skip_serializing_if = …)]` and `#[ts(optional)]`.
  Nothing is renamed, retyped or removed; every JSON written so far must deserialize and render unchanged.
- `DiagramError` (`#[serde(tag = "code")]`) gains new codes (`too_many_objects`, `construction_cycle`,
  `unknown_reference`, `invalid_data`, …). Each has a Hungarian text in the frontend copy. The frontend maps an
  unknown code to the generic "Az ábrát nem sikerült megrajzolni" text, so an older UI never shows raw codes.
- Every kind has `validate(&spec) -> Result<(), DiagramError>` that runs before rendering and enforces **hard
  limits** (vertices, edges, objects, data points, ticks, construction depth). Limits are constants in the kind's
  module and listed in its rustdoc.

### 2. Golden lock
- The existing 42 snapshots are the golden set. A commit that changes any of them is a **golden update**: it contains
  nothing else, explains the visible change, and is reviewed with before/after renders.
- A **legacy corpus test** (`crates/diagrams/tests/legacy.rs`) loads frozen spec JSON
  (`tests/legacy/*.json`) and checks that each deserializes, renders, passes the lint, and that the SVG's SHA-256
  matches the stored value.
- A shared **SVG lint** (`crates/diagrams/tests/support/mod.rs`, `roxmltree`; moved out of the snapshot suite
  unchanged) runs over every snapshot of every kind: well-formed XML, bounded positive `viewBox` equal to the px
  size, explicit `stroke`/`stroke-width` on every shape, colours only `#000`/`#fff`/`none`/`#a6a6a6`, no
  `class`/`style`/`opacity`/`filter`/`<pattern>`/`<image>`/`<foreignObject>`, no `NaN`/`inf`, escaped text, every
  `<text>` anchor inside the `viewBox` in the Libertinus stack. New kinds call the same `lint_svg`.
- The legacy corpus holds, at the start of v2: every snapshot case (42), every seed-pack figure (6) and every figure
  of the AI fixture corpus (5). `HM_DIAGRAMS_BLESS=1` rewrites the hashes for a golden update.

### 3. Never panic, bounded, deterministic
- A proptest per kind: any deserializable spec either renders or returns a `DiagramError`, never panics, and renders
  in under 50 ms (release) / a generous bound in debug.
- Output is deterministic: numbers are written with at most 2 decimals (existing `num::c`), iteration order is the
  spec's order, automatic graph layout uses a fixed seed. Same spec → same bytes. Content hashes and dedup
  (ADR-024) depend on this.

### 4. Shared drawing primitives
New kinds use shared builders in `draw.rs` (and the rich-label typesetter in `svg.rs`) instead of private copies:
arrowheads, braces and dimension lines, equal-length ticks (exists), parallel marks, angle arcs with 1–3 arcs and
bisector label placement, right-angle mark (exists), hatch fills for polygons/circles/sectors (the Venn clip-path +
line technique generalized), and a deterministic label placer that scores candidate positions against placed labels,
strokes and the frame.

**B&W fill palette** (series and shaded regions, in this order): diagonal hatch, cross hatch, horizontal hatch,
dotted, solid black, white (outline only). No colour ever, so the photocopier result equals the screen.

**Rich labels**: labels stay canonical LaTeX in the spec. `svg.rs` renders a small, closed subset (italic variables,
sub/superscripts — exist; new: `\vec{a}`, `\overrightarrow{AB}`, `\overline{AB}`, stacked simple fractions, `°`,
`\sqrt{…}` with vinculum). Anything outside the subset prints as plain text through `hm-math-core`'s plain-text
emitter (INV-02: one normalizer, no ad-hoc parsing in the UI or in a renderer). A single letter right after a
number and a space is a unit (`30 m`, `2 l`) and prints upright. *Phase 0 status:* `\vec`, `\overrightarrow`,
`\overline`, `\sqrt` and `^\circ` are implemented; stacked fractions follow with the first kind that needs them.

### 5. Physical sizing
`RenderOpts { print_width_mm: Option<f64> }` and `render_with(spec, &opts)`. With a width, font sizes, stroke widths
and dot radii are scaled so they print at a constant physical size (labels ≈ 10 pt, main stroke ≈ 0.45 mm, grid
≈ 0.2 mm). `render(spec)` stays exactly as today and equals `render_with(spec, &RenderOpts::default())`.
New kinds honour the width from day one; each of the five old kinds opts in later in its own golden-update commit.
Exporters already resolve the figure width (`content.rs`) and pass it through.

### 6. Hit regions
`hit_regions(spec) -> Vec<HitRegion { id, kind, path }>` (path in viewBox units) and the IPC command
`diagram_hit_regions`. It generalizes `venn_regions` for click-to-edit overlays (bars, vertices, points, regions,
labels). `venn_regions` stays as a thin alias; `render_diagram`, `venn_regions` and `default_diagram` keep their
signatures. Hit regions are never part of an export.

### 7. Studio shell and demo mode
- The tab strip becomes a gallery ("Milyen ábrát készítesz?") grouped by topic, with recently used kinds and
  searchable presets. Each kind's form is a standalone Svelte component with props `{ spec, onChange }`, copy in
  `i18n`, styling through tokens only, so the ongoing UI redesign can re-skin it without touching logic.
- The TypeScript mock renderers are **not** extended to new kinds (they would duplicate and drift from Rust).
  `cargo test` writes `apps/desktop/src/lib/diagrams/mock/samples/<kind>[-<preset>].svg` the way ts-rs writes
  bindings; `verify.sh` fails if they are stale. In demo mode the new kinds show the sample with a "Bemutató mód"
  badge. The five old kinds keep their mocks.

### 8. AI variants: static until checked
A kind is **dynamic** for AI variants (the model may return a changed spec) only once a deterministic consistency
checker exists for it in `hm-math-core::verify` (numbers in the text vs. numbers in the spec) and its schema block is
in `hm-ai/src/prompts.rs` — both in the same change. Until then the kind is **static**: the variant pipeline keeps the
figure unchanged and shows the existing static-figure notice (`HU_STATIC_FIGURE`, "Az ábra nem frissült
automatikusan — ellenőrizze a számokat!"), exactly as for raster figures today. Status per kind is a single table in
`hm-ai` (`figure_policy(kind)`), tested.

### 9. Packs
Packs stay `hahnpack-v1`; new kinds are additive. An app that does not know a kind rejects that one problem with its
existing clear warning (behaviour kept and tested).

### 10. Definition of done per kind
spec + `validate` + renderer + snapshots (default, presets, blank modes, edge cases) + SVG lint + proptest + Studio
form + mock sample + Hungarian copy + alt text (`alt_hu`) + AI status (checker or explicit static) + export-gate
fixture + ts-rs bindings. The milestone reviewer checks this list.

## Options considered

| Option | For | Against |
|---|---|---|
| **Additive variants in the existing `DiagramSpec`** (chosen) | one IPC surface, one export chokepoint, old JSON untouched | `spec.rs` and `lib.rs` grow; merge contention (one integrator per phase) |
| A separate `DiagramSpecV2` enum with conversion | clean slate | two code paths, conversion bugs, every consumer changes |
| Embedding an external geometry/plotting engine (GeoGebra, a JS plotting library) | many features at once | online or large runtime, not print-clean B&W, breaks INV-04 and the Rust-only render path |

## Consequences
- Old figures print byte-identically until a deliberate golden update.
- Each new kind is an independent module (`chart.rs`, `graph.rs`, `geometry.rs`, …) that a subagent can own;
  `spec.rs`, `lib.rs`, the `KINDS` list and `hu.ts` are integration points owned by one person per phase.
- Demo mode shows real renderer output for new kinds, but not live edits.

## Notes

### Graph kind conventions (2026-12-08)
- Degrees come from `hm_math_core::graph::degrees`. A loop counts 2, and a directed edge counts at both ends
  (in-degree plus out-degree). The degree sum is therefore always twice the edge count, as in the textbooks.
  Havel–Hakimi (`havel_hakimi`) builds the "Fokszámsorozatból" preset deterministically. When no graph exists,
  `SequenceError::detail_hu` explains why in Hungarian.
- Layouts: `circle` places the first vertex at the top and goes clockwise (two vertices sit side by side). `grid`
  uses rows of ⌈√n⌉. `manual` uses the vertices' `pos` with y pointing up; a missing `pos` falls back to the circle
  slot. `auto` is Fruchterman–Reingold started from the circle with a fixed-seed jitter, and runs exactly 300
  iterations.
- Physical sizing: the default print width is 70 mm. Without an explicit width, neighbouring vertices of
  `circle`/`grid`/`auto` layouts stay at most 22 mm apart, so a small graph does not fill the column. An explicit
  `print_width_mm` and the `manual` layout always use the full width.
- Parallel edges fan out as quadratic curves, 12 px apart at their apex. Loops are drawn in the widest free angle
  at the vertex. Labels (vertex names, degrees, edge weights) go through `LabelPlacer`, with the strokes blocked.
- Hit regions: one `Point` per vertex, with id `vertex:<id>`, for the Studio's click-two-vertices editing.
- Dragging vertices (2026-12-09): the Studio's preview lets the teacher drag a vertex, or nudge it with the arrow
  keys. The first move pins every vertex where it is drawn and sets `manual` with the new optional
  `positions_mm: true`. With that flag, `pos` is in millimetres on paper: the graph is drawn at that size and only
  shrunk when it is wider than the print width. So a drag changes neither the graph's size nor its other vertices.
  Without the flag, manual positions are still scaled to the full width (a map typed in any unit). Specs saved
  before this change have no flag and render exactly as before, so the legacy corpus is unchanged. Later moves shift
  the stored `pos` directly, so quick repeated moves add up even before the preview has re-rendered.
- AI policy: static for now (`HU_STATIC_FIGURE`). The degree and edge-count checker is a later step.

### Coordinate extensions (2026-12-08)
- All new fields are optional and skipped when empty (`x_title`, `y_title`, `x_step`, `y_step`, `lines`,
  `segments`, `polygons`, `circles`, `vectors`; `FunctionPlot.domain`, `FunctionPlot.line`). Old JSON round-trips
  byte for byte (`tests/coordinate_v2.rs::old_json_round_trips_without_new_keys`), and the golden set is unchanged.
- Domain ends reuse the number line's `Endpoint {value, closed}`: closed is a filled dot, open is an empty one. At a
  jump the empty dot is drawn first, so a filled dot at the same place wins. Curves are drawn on the closed hull of
  the domain; only the dots show whether an end is included.
- `Piecewise` holds up to 6 pieces, and pieces cannot be piecewise themselves. `ThroughPoints` holds 2–30 points
  with strictly increasing x. It is drawn as a broken line, or with `smooth` as a Fritsch–Carlson monotone cubic,
  which never overshoots between nodes. Both are labelled by the function's name only. The TypeScript demo
  renderer mirrors both.
- Up to 6 functions, told apart by `LineStyle` (solid, dashed, dotted `0.5 3.5` with round caps, dash-dot).
- `x_step`/`y_step` put ticks and grid at every step, with labels at the smallest multiple ×1, 2, 5, … that fits.
  At most 200 steps per axis. Axis titles print upright at the arrow tips. Leaving out negative quadrants means
  `x_min = 0` / `y_min = 0`, so no separate flag is needed.
- **Deferred:** a per-axis unit length in mm. The coordinate kind is not physically sized yet (§5), so a millimetre
  unit could not be honoured. It comes with the coordinate kind's physical-sizing golden update. Half-planes are
  deferred to a later phase, as planned.
- AI policy table: `hm_ai::figure_policy`. `chart` and `graph` are static, and so is a coordinate figure with any
  through-points curve. (Superseded: charts and graphs became dynamic in A.9, through-points curves in ADR-032.) `convert::problem_for_ai` sends only dynamic figures to the model and sets the static-figure
  notice for the rest.

## Notes (A.9, AI variant consistency checks)
- Charts, graphs and geometry scenes are now **dynamic**, with limits on what the model may change
  (`hm-ai::pipeline::leaf_allowed`):
  - charts: data, categories, titles and the axis range;
  - graphs: edge and vertex labels only (structure and ids stay);
  - geometry: point and object labels only (positions stay, ADR-023 §5).
- Check (`hm_math_core::verify::figures::check_figure_text`, pure): if a figure number appeared in the original
  statement, its new value must appear in the new statement. "Figure numbers" covers data values, numbers inside
  labels (`m = 4 cm`), and chart totals.
  - Written precision sets the tolerance: `3,33` matches 10/3.
  - Unchanged numbers, and numbers the text never quoted, are not checked.
  - A failure is `figure_text_mismatch`, which gives the amber state and is fed back to the model on retry.
  - (2026-12-10) Solids (`shape`, label keys `a b c m r`) and triangles (side labels): a label with one number must
    state the drawn dimension wherever the original's did (`figure_label_mismatch`). Captions and figure rows of the
    original must survive (`figure_caption_missing`, `figure_row_split`, ADR-028).
  - (2026-12-10) The figure ↔ text check also covers coordinate systems (marked points, formulas), number lines
    (interval ends, points) and Venn region texts; axis ranges, steps and counts are not tied to the text.
  - (2026-12-10) Probability trees are dynamic: only names, edge probabilities and leaf results change; the branches
    under every node must add up to 1 (`tree_probabilities_sum`) and a leaf `result` must be its path product
    (`tree_product_mismatch`), rounded decimals within 0,02; symbolic probabilities (`p`) are not checked, and a tree
    that already broke these rules in the original is not checked at all (a "find the mistake" task). Triangle labels
    are compared with the drawn sides (`effective_sides`: right, isosceles, equilateral). A figure moved into a text
    line fails with `figure_not_on_own_line`.
- Older kinds keep their behaviour (all leaves, no text check) so existing variants do not change. New kinds (tree,
  revolution) start static.

### Notes (A.7): Venn and number line extensions (2026-12-09)
- Venn: `layout` (`standard` | `nested` | `disjoint`, omitted = `standard`) and `boxed_names` (omitted = off).
  `nested` draws B inside A; with three sets the chain C ⊂ B ⊂ A (a free three-way nesting such as B and C both inside
  A is not offered). `disjoint` keeps the circles apart. Region ids keep their meaning (the letters of the sets that
  contain the region), so B inside A has `a`, `ab` (and `abc`), and a disjoint layout has `a`, `b`, `c`. Regions that
  do not exist are absent from `venn_regions`, and shading or text for them is ignored. The alt text names the
  nesting (`B ⊂ A`) or says the sets share no element.
- Region texts shrink automatically (15 px down to 8 px in half-pixel steps) when wider than the horizontal run of the
  region at the text position; text that fits is drawn exactly as before. Set names inside a shaded region get a white
  knockout box. Boxed names are drawn with a white-filled rectangle. The universe label stays `H` by default; the form
  offers `U` as a quick button (it is just `universe_label`).
- Number line: up to 4 intervals (was 2), one row each, 18 px apart. `points` holds up to 12 single marked points
  (`NumberLinePoint {value, closed, label}`) drawn on the axis with an optional label above; labelled points lift the
  interval rows by 18 px, so specs without points are unchanged. `blank: axis_only` (new enum `NumberLineBlank`,
  omitted = `none`) prints only the axis and ticks; intervals and points are left out. Fill-in tick boxes
  (`blank_labels`) keep working with it. `invalid_count` now means more than 4 intervals or more than 12 points.
- The old rule "a third interval is an error" changed to "a fifth interval is an error" in `invalid_inputs`; no
  snapshot or legacy corpus entry changed. New snapshots: `tests/venn_number_line.rs`. AI policy is unchanged (both
  kinds stay dynamic; the prompt does not describe the specs, so no schema block changed).
- The TypeScript demo renderers implement layouts, boxed names, text shrink, four rows, points and the axis-only mode.

### Notes (A.6) — solids extension of `shape` (2026-12-09)
- Strictly additive. New `ShapeKind` values: `prism` and `regular_pyramid` (regular n-gon base, `n` = 3–8, 0 reads as 3),
  `tetrahedron` (regular, edge `a`), `corner_tetrahedron` (three right angles at A, edges `a`, `b`, `c`, with the
  Hungarian right-angle marks), `truncated_cone` (`r` base, `r2` top, `h`), `truncated_pyramid` (square, `a` base
  edge, `a2` top edge, `h`) and `hemisphere` (`r`). New optional fields `n`, `a2`, `r2`, `space_diagonal`,
  `face_diagonal`, `diagonal_angle`, `inscribed_sphere` and `section` (`diagonal` | `midpoints`) are skipped when
  default, so old JSON and every existing snapshot stay byte-identical (`tests/solids.rs::old_json_round_trips_*`).
- Drawing reuses the cavalier projection and the convex `polyhedron` helper (hidden edges dashed). Base rings start
  at the front-left vertex (A), then run counter-clockwise; the apex or top ring continues the lettering (A–P).
  A frustum's top must be smaller than its base (`r2 < r`, `a2 < a`), otherwise `InvalidDimension`; the Studio
  explains it in Hungarian (`frustumTop`). Truncated-cone silhouettes are the exact tangents of the full cone.
- Label keys: `a`, `b`, `c`, `m`, `r`, `s` as before; frusta use `b` for the top edge or radius; `t` labels the base
  face diagonal and `w` the angle (default α). The `d` label still draws the space diagonal on its own.
- Options apply to cube and cuboid (space and face diagonal, angle between the space diagonal and the base, section) and
  to cube and cone (inscribed sphere); on other solids they are ignored. Sections are hatched through the shared
  `fill_region` (clip path + lines, no `<pattern>`): `diagonal` is the rectangle through two opposite vertical edges,
  `midpoints` the triangle through the midpoints of the three edges at the front-top-left vertex.
- Demo mode: the TypeScript renderer does not draw the new solids. It shows the real renderer's sample of the chosen
  solid (`SOLID_SAMPLES`, generated by `mock_samples`) with the existing demo note; options on cubes and cones get a
  "simplified" note. The AI prompt describes the new optional fields; `shape` stays dynamic in the figure policy.
- Not done: the `revolution` kind (rotating a profile) and nets are left for a later step.

### Notes (A.8) — probability tree kind `tree` (2026-12-09)

- **Data model: a recursive node list, not a level description.** `TreeSpec { root, branches, orientation,
  show_outcomes, show_product }`, where a `TreeNode` is `{ label, prob, children, result }` (`prob` is the label on
  the edge into the node). A level-based description (`levels: [{branches, probs}]`) can only say "the same
  probabilities under every node", which is wrong for drawing balls without replacement (3/5 then 2/4 or 3/4).
  Uneven trees (a branch that stops early) come for free. Uniform trees stay easy in the Studio: the form is an
  outline with one row per branch, and "Szint hozzáadása" copies the first level under every end (coin tossed twice
  = add one level to a one-level tree).
- Limits (`InvalidCount`): 1–4 levels, at most 6 branches per node, at most 64 leaves. Text limits (`InvalidData`):
  labels and results up to 40 characters, probabilities up to 16. Every new field is optional with a default, so the
  smallest valid JSON is `{"kind":"tree","branches":[{"label":"A","prob":"p"}]}`.
- Probabilities are free text (`0,3`, `1/6`, `p`). A decimal point between digits prints as a comma.
- **Product column** (`show_product`): `P(FF) = 0,09` per leaf. The outcome name is the node labels along the path
  (`FF` when every label has at most two characters, else joined with `, `). The value is exact rational arithmetic
  (`i128`, overflow-checked) over the edge labels that parse as numbers: decimals give a decimal when the result is
  exact (at most 8 places), fractions give a reduced fraction. If any label on the path is symbolic the labels are
  joined with `·` (`p · q`). A leaf's `result` overrides the computed text. `show_outcomes` alone prints only the
  outcome name.
- Layout: physical sizing like `graph` (default 100 mm, 50–170 mm), labels about 10 pt. Left-to-right leaves are 30 px
  apart and the level gap fills the width (44–120 px); top-down leaves are as far apart as their widest text needs.
  A tree that is naturally wider than the print width keeps its label size and is scaled down by the exporter.
  Edge labels sit beside the edge, on the outer side, found by the shared `LabelPlacer`.
- Hit regions: one `Point` per node, `node:<i>.<j>…` (child indices from the start). The Studio does not use them yet.
- AI policy: `Static` until a consistency check exists (the probabilities of one node should sum to 1, a candidate
  check for A.9). Alt text lists the first level and, with the product column, every outcome.
- The Studio presets (coin twice, balls without replacement, die three times) are plain TypeScript builders in
  `treeForms.ts`; the default mirrors `default_spec("tree")`. The two-dice outcome table is a table, not a figure
  (A.8), and is not part of this kind.
