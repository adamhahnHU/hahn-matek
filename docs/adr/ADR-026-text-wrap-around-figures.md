# ADR-026 — Wrapping text around figures and images

Status: Accepted (2026-12-08). The Typst technique (§4) was decided by the Phase 0 spike (§7): **Option 2,
block-level wrap**. Track C of the expansion plan.

## Context

The standard érettségi layout puts the figure on the right and the statement and sub-parts on the left. The teacher
imitates this in Word with floating pictures or two-column "text | figure" tables, and our sheets cannot do it: a
`figure` block is always on its own line (left, centre or right aligned). Typst 0.15 has no native text wrap
(`place(float: true)` floats only to the top or bottom of the page). Whatever we do must look the same in the editor,
in the PDF (the reference) and in Word.

## Decision

### 1. What the teacher gets (UX)
- Figure toolbar alignment: **Balra · Középre · Jobbra**; for left and right one more toggle **"Szöveg
  körbefuttatása"**. A one-click preset **"Ábra jobbra, szöveg mellette"** sets right + wrap.
- Dragging a figure to the left/right edge shows a ghost of the wrapped layout and snaps into wrap mode; dragging
  it back to the middle unwraps it.
- Guard-rails instead of surprises:
  - the text column beside a figure is at least 60 mm; if a figure would leave less, the toolbar offers "Kisebb ábra
    (55 mm)" and wrapping stays off until the width allows it;
  - wrapping never crosses the end of the task and never flows into answer spaces (ADR-019 blocks start below the
    figure);
  - in two-column sheets, wrapping stays inside the column.
- The same applies to uploaded images (they are `figure` nodes) and to a `figureRow` as a whole (ADR-021 A.10).
- Importer: Word pictures anchored with square/tight wrap and two-cell "text | picture" layout tables become a
  right-aligned wrapped figure.

### 2. Semantics
A wrapped figure applies to the blocks that **follow it in the same task**, until the wrap region is filled (the
following content is as tall as the figure) or the task ends. A wrapped figure as the last block of a task behaves
like a non-wrapped one. The solution sheet uses the same layout. When the wrap region does not fit on the current
page, the figure moves to the next page together with its text (the region is kept together).

### 3. Data model
- Tiptap `figure` attrs: `align` (exists) + `wrap: boolean` (default `false`).
- `hm_math_core::doc::Block::Figure { ref_id, width_mm, align, wrap }` with `#[serde(default)]`; `wrap` is only
  meaningful with `align` left/right (centre + wrap is normalized to no wrap). Markdown round-trip (packs, AI) carries
  it as an attribute. No other change: documents without the attribute print exactly as today.

### 4. Rendering — two candidate techniques, chosen by the spike
- **Option 1 — line-level wrap in Typst.** Vendor the MIT-licensed text-threading package *meander* into the embedded
  Typst world (served from memory by `world.rs`; offline, no package download, INV-04). The paragraphs after the
  figure are threaded line by line into the narrow column beside it and then the full width below. Editor: CSS
  `float` with a margin gives the same line-level behaviour.
- **Option 2 — block-level wrap, in-house.** A greedy rule: following blocks go beside the figure while their
  cumulative height stays below the figure's height; the rest goes full width below. Typst does this with
  `context` + `measure` in a template function `hm-wrap`. The editor runs **the same algorithm in TypeScript** over
  measured DOM heights, so it shows exactly what prints. Shared JSON test vectors run in Rust (through the Typst
  output) and in Vitest.

**Spike exit criteria** (Option 1 must pass all, otherwise Option 2 ships): 10 wrap fixtures built from érettségi
layouts in the corpus render correctly with `a)`–`c)` lists, inline and display maths, and a page break inside the
region; export time grows < 10 %; the package needs no network or file-system access; licence compatible.

### 5. Word export
In both options DOCX uses a native floating picture (`wp:anchor` with `wrapSquare`, side = the figure's alignment,
distance 3 mm), anchored to the first paragraph after the figure. Word's own line breaking will differ slightly; the
PDF preview remains the reference.

### 6. Limits
At most one wrapped figure active at a time per task (a second wrapped figure starts after the first region ends);
figure width ≤ text width − 60 mm; wrapped `figureRow` only as a whole.

### 7. Spike result
Spike of 2026-12-08 (`crates/export/src/wrap_spike.rs`, kept as a test module):

- **Option 1 was not evaluated.** The Typst package host is not reachable from the build environment, so *meander*
  could not be fetched and inspected. Per the exit rule, Option 2 is the shipping technique. Option 1 can be
  revisited later as a quality upgrade (line-level wrap) without changing the data model or UX.
- **Option 2 works** in the embedded Typst 0.15: `hm-wrap(fig, side, gap, min-text, blocks)` built from `layout`,
  `measure`, a two-column `grid` and an unbreakable `block`. All 10 fixtures pass layout assertions on real glyph
  positions: paragraph right and left, `a)–c)` list, inline maths, display maths, figure taller than its text, text
  much longer than the figure (continues at full width), region near the page end (figure and its text move to the
  next page together), figure too wide for a 60 mm column (prints unwrapped), single block at the end of a task.
- **Rule refinement found by the spike:** pure "add blocks while the text is lower than the figure" left a long
  last paragraph hanging far below the figure in a narrow column. The rule is now: a later block stays beside the
  figure only if it ends at most `max(¼ figure height, 2,4 em)` below the figure; otherwise it and everything after
  it continue at full width. The TypeScript twin in the editor must use the same rule and constants.
- **Timing** (release, 10 fixtures × 5, cache evicted): 0,8 ms → 2,0 ms per tiny one-figure document (ratio 2,66),
  i.e. about 1,3 ms extra per wrapped figure, from measuring each candidate block once. The < 10 % criterion refers
  to whole-sheet exports and is checked by a timing test on the Phase 5 export-gate sheet; at about 1,3 ms per
  wrapped figure it is not expected to be at risk.
- **Consequences for Phase 5:** a list of sub-parts counts as one block today; `hm-wrap` should receive list items as
  separate blocks (so `a)` can sit beside the figure and `c)` below it) while numbering continues. Display maths and
  answer spaces stay outside the region (answer spaces start below it, §1).

### 8. Implementation notes (Phase 5, 2026-12-10)

- **Model and markdown.** `Block::Figure { wrap }` (`#[serde(default)]`, written only when true; centre + wrap is
  dropped on parse). Markdown-math: a single figure line ending in `{wrap=right}` or `{wrap=left}`
  (`![felirat: …](diagram:x){wrap=right}`); a figure row never takes the suffix (the line stays text). AI variants keep
  the original `widthMm`, `align` and `wrap` by figure id (`keep_figure_widths` in `hm-app::convert`), so a model can
  neither drop nor invent a wrap. The érettségi importer's dangling-reference filter reads the id up to `)`.
- **Typst.** The production `hm-wrap(fig, side:, gap: 4mm, min-text: 60mm, units)` in `template.typ` takes
  `(body, after)` units: a paragraph, bullet list or table, or **one item of a numbered/sub-part list** (numbering
  continues through `enum(start: n)`). `after` is the sub-part's answer space; a unit with one is the last unit beside
  the figure, and its answer prints below the region (indented like a sub-part). Display maths, another figure or a
  figure row end the candidates. The Rust side (`typst_markup::wrap_units`, `seq`) is shared by the student body,
  statements and solutions, so the solution sheet has the same layout. A figure wider than the column − 64 mm keeps
  its width and the template prints it unwrapped (0,5 pt tolerance at the limit). **Wrap is task-level
  only**: a wrapped figure inside a list item, table cell or the scoring guide prints as an ordinary figure on its
  side, in the PDF, in Word and in the editor (whose toolbar offers no wrap there).
- **One rule, two implementations, one set of vectors.** `crates/export/tests/fixtures/wrap_vectors.json` is run
  against the real `hm-wrap` template (`wrap_tests::shared_vectors_match_the_typst_template`, fixed-height boxes) and
  against the editor's TypeScript twin (Vitest). A change to the rule changes the vectors.
- **Word.** A captionless wrapped figure is a `wp:anchor` (square wrap, text on the other side; the gap is 4 mm
  like the PDF, not the 3 mm of §5), anchored in the next paragraph of the same sequence. A captioned one is a floating borderless one-cell
  table (`w:tblpPr`, picture + caption), because a floating picture cannot carry a caption paragraph. The region is
  closed with a "clear all" line break (`w:br w:clear="all"`) at the end of the last paragraph before an answer space,
  display maths, a figure or the end of the statement, so those start below the figure as in the PDF. A wrapped figure
  with no paragraph after it prints as an ordinary inline figure. Word decides itself how much text goes beside the
  picture (line-level); the PDF stays the reference.
- **Importer.** `wp:anchor` with `wrapSquare`/`wrapTight`/`wrapThrough` → wrapped figure; the side from
  `positionH/align` (`left`/`inside` = left, others right) or, with an offset, right when it starts past 60 mm. The
  figure is placed before the text of its paragraph. A one-row, two-cell table with a picture-only cell and a text
  cell becomes a wrapped figure on the picture's side followed by the text cell's paragraphs (no "táblázat" warning).
  Our own `.docx` output round-trips (`our_wrapped_figure_survives_a_word_round_trip`).
- **Timing.** The export gate sheet with every figure wrapped: +0,9 % fresh-compile time (budget 10 %,
  `wrapped_figures_cost_under_ten_percent_export_time`, run by `verify.sh full`).
- **Editor.** `wrap-layout.ts` is the TypeScript twin (`wrapSplit` = the rule, `wrapRegions` = `wrap_units`), run on
  the shared vectors. `wrap-dom.ts` measures the figure and the candidate blocks as hidden clones at the column width,
  with mm → px from the sheet scale, so whether the 60 mm column fits is decided exactly as in print. A ProseMirror
  plugin (`tiptap/wrap-ext.ts`) applies node decorations: the figure floats to its side, beside blocks get a margin,
  the first block below clears. The same code drives the read-only paper view (`DocView`). Toolbar: "Szöveg
  körbefuttatása", "Ábra jobbra, szöveg mellette", and when the figure is too wide a hint and "Kisebb ábra (55 mm)".
  In a two-column sheet the widest wrappable figure (17 mm) is below the minimum figure width, so wrap is not offered.
- **Not done yet** (in `docs/plans/BACKLOG.md`): drag-to-edge snapping; wrapping a `figureRow` as a whole; Option 1
  line-level wrap; the editor's beside/below split uses screen heights and can differ from print in borderline cases.

## Options considered

| Option | For | Against |
|---|---|---|
| **Line-level (Option 1) or block-level (Option 2), decided by a spike** (chosen) | true wrap if it is robust; a guaranteed in-house fallback | Option 1 adds a vendored package; Option 2 is coarser (whole blocks) |
| Two-column grid (text left, figure right) for the whole task | trivial in Typst and DOCX | text never flows under the figure; long statements look wrong; not what Word users expect |
| Wait for native wrap in Typst | no work | not on a known timeline; the teacher needs it now |

## Consequences
- Old documents are unaffected (`wrap` defaults to false).
- The editor, PDF and Word all show a wrapped layout; small line-break differences in Word are accepted.
- Track A.10 (captions, figure rows) and this ADR touch the same doc-model code; they ship in that order.
