# ADR-027 — Answer spaces v2: figure blanks, fill-in tables, choice and true/false grids, answer keys

Status: Accepted (2026-12-08). Extends ADR-016 (answer-space resolution) and ADR-019 (answer spaces per sub-part).
Track D of the expansion plan.

## Context

Answer spaces today (`hm-store::model::AnswerSpace`): `none`, `lines`, `grid`, `blank`, `coordinate`,
`value_table`, `short_answer`. The corpus asks students to do much more on the paper itself: shade a blank Venn
diagram, mark an interval on an empty number line, draw the edges of a graph whose vertices are given, fill in a box
plot template, complete a table with given and missing cells (triangle data, three forms of an interval,
classifications), write the letter of the correct answer into a box, circle I/H for statements. Solution sheets
never print answer spaces (ADR-019), so there is also no answer key for any of this.

## Decision

### 1. New variants (additive, `#[serde(tag = "kind")]`)

| Variant | Prints | Answer key |
|---|---|---|
| `figure { spec, solution_spec? }` | any diagram (ADR-021) as a work area: blank Venn, number line axis only, graph vertices only, empty chart axes, coordinate grid with axis titles, blank geometry outline | `solution_spec` rendered (shaded Venn, drawn interval, edges, bars) |
| `table { rows, cols, header_row, header_col, cells: [given(text) \| blank], solution?: [text], merged? }` | a general fill-in table; given cells printed, blank cells empty with writing height | blank cells filled from `solution` |
| `box_plot_template { axis: {min, max, step} }` | the official template: a row minimum / alsó kvartilis / medián / felső kvartilis / maximum and a scaled axis | the five values and the drawn box (computed by `hm_math_core::stats`, ADR-022, when the data is known) |
| `choice { label? }` | "A helyes válasz betűjele:" + an érettségi-style box | the letter |
| `true_false { count, labels? }` | the I/H grid for statements A, B, C, … (circle the answer) | the marked grid |

`ValueTable` stays as it is (it is a special case of `table`; no migration). Every new variant is resolved, clamped
and rendered in `hm-export::answer` for both Typst and DOCX, inside the ADR-019 part slots. Figure work areas use
`render_with` with the slot's width (ADR-021 §5). Limits: tables ≤ 12 × 12 cells; figure specs follow their kind's
`validate`.

### 2. Answer keys on solution sheets
The ADR-019 rule "solution sheets print no answer spaces" becomes: **solution sheets print the filled version of
structured spaces** (`figure`, `table`, `box_plot_template`, `choice`, `true_false`) **when a key exists**, and
nothing otherwise. Lines, grid, blank, coordinate, value table and short answer keep their current behaviour.

### 3. Editor UX (`AnswerSpacePicker`)
- A second row of kind tiles with text labels: *Ábra · Táblázat · Doboz-ábra · Betűjel · Igaz/Hamis*.
- **Ábra** opens the Diagram Studio in "kitöltendő" mode: blank presets per kind (e.g. "Üres Venn-diagram (3
  halmaz)", "Számegyenes jelölés nélkül", "Gráf csak csúcsokkal") and a "Megoldás rajza" tab for the key, which starts
  as a copy of the blank figure.
- **Táblázat** is a WYSIWYG grid like the value-table editor: click a cell to toggle *adott / kitöltendő*, type the
  key into blank cells, add/remove rows and columns, mark header row/column.
- **Doboz-ábra** asks only for the axis (or takes it from the data in the problem).
- **Betűjel / Igaz/Hamis** ask for the key (letter; I/H per statement); the statement count is detected from the
  problem's lettered list when present.
- Size presets and direct manipulation on the paper preview, as for the existing spaces. Missing keys show a quiet
  hint "Megoldókulcs nélkül a megoldólapon nem jelenik meg", never an error.

### 4. AI variants
Keys of structured spaces are recomputed deterministically where possible (table cells from `stats` or triangle
solving; `solution_spec` re-derived for kinds that are dynamic per ADR-021 §8). Otherwise the existing amber notice
`HU_ANSWER_SPACE` ("A válaszhely adatai … nem frissültek megfelelően.") is shown.

### 5. Packs and compatibility
Answer spaces live on sheet items (worksheet JSON), not in the bank or packs; no migration. Today an unknown
answer-space kind makes the whole worksheet fail to load. So the **first** Phase 4 change, shipped before any new
variant is written, makes `AnswerBlock` deserialization tolerant: an unknown kind is dropped from that slot with a
Hungarian notice on the sheet, and the rest of the sheet loads (tested). A sheet saved with new kinds and opened in a
version without them then degrades gracefully instead of failing.

## Options considered

| Option | For | Against |
|---|---|---|
| **New structured variants + keys** (chosen) | prints what the corpus needs; keys make solution sheets complete | more editor UI |
| Use `blank` + an image of the template | no new code | not editable, no key, wrong sizes |
| Put true/false and multiple choice into the problem content | one place | content is shared by bank, packs and AI; answer layout is a sheet concern (ADR-019) |

## Consequences
- Worksheets cover the "fill in / draw / circle" tasks of the corpus with print-clean templates.
- Solution sheets show filled templates, a step towards complete answer keys.
- Phase 4 depends on the Phase 1 kinds (chart, graph, coordinate extensions) for blank figures and their keys.

## Implementation notes (Phase 5, 2026-12-10)
- Model (`hm-store::model`): `choice { label?, key? }`, `true_false { count, key?: [bool] }`,
  `table { header_row, header_col, cells: [[{ given?, key? }]] }`, `box_plot_template { min, max, step, key?: [5] }`,
  `figure { spec, solution_spec?, width_mm? }`. `AnswerSpace::has_key()` decides whether the solution sheet prints it.
  Merged header cells were not built (see BACKLOG).
- Tolerant loading: every answer block is parsed on its own; an unknown kind is dropped and counted in
  `SheetItem.unreadable_answers` (never written back), and the editor shows a Hungarian notice. An unknown
  `default_answer` reads as none.
- `hm-export::answer::sanitize` clamps the new kinds: key letters upper-cased (at most 4 characters), at most 12
  statements, tables padded to a rectangle and capped at 12 × 12, box-plot axis ordered with a "nice" step when the
  stored one is unusable, keys kept only when they are 5 finite numbers (then sorted), figure width 20–170 mm.
- PDF (`template.typ`): `hm-choice`, `hm-true-false` (the key is circled), `hm-answer-table` (header cells shaded),
  `hm-box-plot` (the five labelled cells above a generated axis SVG; the key also draws whiskers, box and median),
  figures as `hm-answer-image`. A figure spec that does not render leaves a 40 mm blank work area.
- Solution sheets: after the solution, a "Kitöltött válaszhelyek" block prints every keyed space filled in, with its
  sub-part letter. Spaces without a key, and every older kind, still print nothing there (ADR-019 unchanged).
- Word: the same content as native Word objects: a bordered run for the letter box, ruled tables (I/H, fill-in,
  box-plot cells; header cells shaded), the box-plot axis and figure work areas as PNG + SVG pictures.
- AI variants: fill-in tables with given values and box plots are handed to the model without their keys (it
  rewrites the given cells and the axis); a variant then drops every answer key (letter, I/H, table cells, five
  numbers, filled figure), because a model-written key would be printed unchecked. The teacher fills the keys in
  again; deterministic recomputation is in BACKLOG.
- Box-plot values are bounded (|v| ≤ 10⁹, at most 200 ticks); a key outside the axis widens it. I/H, table and
  box-plot cells narrow to fit a two-column sheet.
- Editor: a second row of tiles (Ábra · Táblázat · Doboz-ábra · Betűjel · Igaz/Hamis), offered only in a task's
  picker (a key makes no sense as a sheet default), each with an in-place editor and a paper preview. Ábra has six
  blank presets and opens the Diagram Studio for the blank figure and for "Megoldás rajza" (which starts as a copy).
  Keyless structured spaces show "Megoldókulcs nélkül a megoldólapon nem jelenik meg."; `unreadable_answers` shows
  a notice under the task. Screenshots: `docs/screenshots/track-d-*.png`.
- Tests: `apps/desktop/src/lib/editor/answer-space-v2.test.ts`, `hm-store` (round trip, `has_key`, unknown kinds), `hm-export::answer_v2_tests` (Typst markup and Word XML
  for student vs solution sheet, PDF/Word without warnings), `hm-app::convert` (what reaches the model).
