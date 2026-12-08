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
