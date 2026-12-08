# ADR-019 — Answer spaces per sub-part and a usable answer-space editor

Status: Accepted (2026-11-30). Extends ADR-016 (answer-space resolution) and ADR-008 §4 (answer spaces in print).
No SQLite migration: the answer layout lives inside the worksheet document (`worksheets.doc_json`).

## Context

A teacher's report on the first answer-space release (one `AnswerSpace` per task):

1. **The editor panel was unusable.** The value-table panel showed tiny MathLive fields with only their keyboard and
   menu toggles visible (values invisible), the panel was clipped by the scrolling desk (kind tiles cut off) and it
   was unclear what each control does.
2. **One kind per task is too coarse.** A task with `a) b) c)` parts often needs different room per part ("a) draw the
   sine graph, b) and c) calculate"). Simply allowing several kinds per task (multiselect) makes the page hectic: the
   spaces pile up after the task, far away from the part they belong to, in an order the teacher does not control.

## Options considered

| | Option | For | Against |
| --- | --- | --- | --- |
| A | **Multiselect kinds per task**, stacked after the task | trivial model change | spaces are detached from their part; order and size unclear; the teacher explicitly rejected it |
| B | **Answer layout keyed to sub-parts**: one slot per detected sub-part (`a)`, `b)`, …) plus one slot "at the end of the task", each slot one kind | the space appears exactly where the student works; each slot stays a simple single choice; layout is predictable | needs sub-part detection; editing the text can orphan a slot |
| C | Free **answer stack** (ordered list of labelled blocks after the task) | flexible | same detachment as A, more UI, more ways to make an ugly page |
| D | **Inline answer nodes** inside the task text (a Tiptap node) | maximal control | answer spaces are a property of a *sheet* (print), not of the bank problem; would change the content model shared by bank, packs, AI and both exporters; a migration of every document |

**Decision: B.** It is the smallest model that matches how the teacher thinks about the task ("under a) a coordinate
system, under b) four lines"), keeps every slot a single choice, and keeps page formatting tidy.

## Decision

### Model (`hm-store::model`)
- `SheetItem.answers: Option<Vec<AnswerBlock>>` replaces `SheetItem.answer`. `None` = follow the sheet default
  (then the document type's preference, ADR-016). `Some(vec![])` = explicitly nothing.
- `AnswerBlock { part: Option<u8>, space: AnswerSpace }` — `part = Some(0)` is `a)`, `Some(1)` is `b)`, …; `None` is
  "after the whole task". At most one block per slot (later duplicates are ignored by the exporters and replaced by
  the UI).
- **Backward compatible**: the legacy field `answer: Option<AnswerSpace>` still deserializes — `Some(space)` becomes
  `answers = Some(vec![AnswerBlock { part: None, space }])`, `null`/missing stays `None`. Only `answers` is written.
  Helpers with a stable API for other code (AI variants copy items): `SheetItem::answer_blocks()`,
  `SheetItem::set_single_answer()`.
- `AnswerSpace::ShortAnswer` gains `label: Option<String>` (text before the line, e.g. `B =`, `A másik befogó hossza`;
  `None` prints `Válasz:`) and `boxed: bool` (érettségi-style framed result box). Both `#[serde(default)]`.
- The sheet default (`WorksheetDoc.default_answer`) and the doc-type default (`PrintPrefs`) stay a single
  `AnswerSpace`; they always print at the end of the task.

### Sub-part detection (identical in Rust and TS)
The sub-parts of a task are the items of the **first top-level ordered list with `a)` numbering** (`ListStyle::
LowerAlpha` / Tiptap `orderedList` with `type: "a"`) in the statement. Nested lists and `1.` lists are not parts.
No such list → only the end slot exists. A block whose part index does not exist any more (the teacher removed a
part) prints at the end of the task, after the other orphans in part order and before the end slot; the editor shows
a short notice so nothing disappears silently.

### Print (Typst + DOCX)
- A part block is emitted **inside** its list item (after the item's own content), so `a) b) c)` numbering stays
  continuous and the space sits directly under its part. It uses the template's `hm-answer` rhythm (3.5 mm above) and
  adds a little room before the next part (`hm-part-answer`). Widths of generated SVG areas (grid, coordinate system)
  are computed for the item's text width (column minus the part indent).
- Short answer: `Válasz: ………… unit` right-aligned in an 85 mm wide area (as before) or, with `boxed`, inside a thin
  frame like the érettségi result boxes (label left, dotted fill, unit right).
- DOCX: the same placement; part blocks are indented to the list item's text.
- Resolution (task → sheet → type) and clamping stay in `answer.rs`; solution sheets never print answer spaces.

### Editor UX
- **Task without sub-parts**: unchanged entry point — one button in the task toolbar, `Válaszhely: 6 sor ▾`.
- **Task with sub-parts**: a compact *Válaszhely* row above the task toolbar with a two-way switch
  `Részfeladatonként | Egy helyen, a végén` and, in per-part mode, one button per slot:
  `a) Koordináta-rendszer ▾  b) 4 sor ▾  c) Nincs ▾  A végén: Nincs ▾`. Switching to per-part pre-fills sensible
  defaults (lines split across the parts, a short answer copied to every part, a coordinate system / table / grid goes
  to `a)` and the others get 3 lines); switching back keeps a single space at the end.
- **Direct manipulation**: the paper preview draws every answer area at its real position (inside the part) and to
  scale. Clicking an area opens the panel of exactly that slot, anchored to the area.
- **Panel** (one component, `AnswerSpacePicker`, props API backward compatible for the sheet form and Settings):
  rendered in a body-level layer with fixed positioning, flips up/down by available room, keeps 8 px from the
  viewport edges, has a max height with internal scroll, follows scrolling/resizing, closes on outside click and
  Escape. Kind tiles: mini picture + name + one-line description. Sizes `Kicsi (30 mm) / Közepes (60 mm) /
  Nagy (100 mm) / Egyéni` with a 5 mm stepper for custom. Coordinate system: `x: −5 … 5`, `y: −4 … 4` with steppers
  and a live mini preview.
- **Value table editor**: a WYSIWYG table shaped like the printed one (row 1: label + given values, row 2: label +
  empty cells). Cells show rendered math; clicking/tabbing into a cell turns it into a plain text field
  (`-2`, `1/2`, `π`, `√2`, `f(x)`); on Enter/leaving the backend normalizer (`normalize_math`) turns it into canonical
  math. To edit an existing value as plain text the backend's plain-text emitter is used (new IPC command
  `math_plain_text`, so the UI never shows LaTeX and never converts math itself). Labelled `+ Oszlop` / `− Oszlop`
  buttons; Hungarian hints explain "Első sor: a megadott értékek (pl. x) · Második sor: ezt tölti ki a tanuló".
  No MathLive fields remain in the panel.

## Consequences
- Old documents keep printing exactly as before (a legacy `answer` becomes one end-of-task block).
- Code that builds `SheetItem` literals writes `answers: None` instead of `answer: None`.
- The exporters' `Task` carries `TaskAnswers { parts, end }` instead of one optional space.
- Removing a part in the text never loses a configured space: it moves to the end until the teacher changes it.
