# Backlog — deferred work (must not be lost)

Items that were consciously left out of a finished milestone. Each one names where it comes from, what is missing
and where to start. When an item is done, delete it here in the same commit (the commit message is the record).
Status of the plan itself: `docs/plans/2026-12-08-figure-engine-expansion-plan.md` (§ Status).

## Track A — figure engine (finished 2026-12-09; these are the leftovers)

### AI variants (A.9 / A.10)
- [ ] **Captions and figure rows survive AI variants.** The pipeline checks only that `diagram:<id>` references
  stay. If the model drops a `felirat:` caption or splits a one-line row, it is lost silently, and a row's `gapMm`
  is lost in the markdown round trip. Fix: check that every original caption and row structure is present (new
  `FailReason`), and carry `gapMm` over like `keep_figure_widths`. Files: `crates/ai/src/pipeline.rs` (around the
  `figure_reference_missing` check), `crates/app/src/convert.rs` (`keep_figure_widths`).
- [ ] **Solids: labels must match dimensions.** `shape` is dynamic, but nothing checks that "a = 7 cm" agrees
  with `a = 7`. Add a deterministic label ↔ dimension check (like `verify::figures`) or make solids static until
  it exists. Same for `triangle` side labels.
- [ ] **A.9 for the older kinds.** The figure ↔ text check covers chart, graph and geometry only. The plan also
  lists coordinate points and lines against the equations in the text, and Venn/number line numbers.
- [ ] **Probability tree AI check** (tree is static now): the probabilities under one node sum to 1, the leaf
  products are consistent, and the numbers match the statement. Then make it dynamic.

### Figures (A.6–A.8)
- [ ] **Bodies of revolution (`revolution` kind):** rotate a profile (rectangle, right triangle, trapezoid,
  composite cylinder + cone) around an axis, hidden contours dashed. Corpus: the érettségi tank problem.
- [ ] **Nets** (`kocka hálója` etc.); a stretch goal in the plan.
- [ ] **Plane sections through chosen points.** Only two fixed presets exist: the diagonal rectangle and the
  triangle through three edge midpoints, both on cube and cuboid. Wanted: sections through chosen edge points, and
  on prisms and pyramids.
- [ ] **Inscribed sphere** exists only for cube and cone. Add the cylinder, the regular pyramid and the sphere
  around a solid.
- [ ] **Angle markings on solids.** Only the space diagonal against the base exists. Add an edge against a face,
  and the angle between two faces.
- [ ] **Venn: general nesting `nested(child, parent)`** (today only B ⊂ A and C ⊂ B ⊂ A). Also: switching
  layout standard → nested → standard loses the shading, because `setLayout` prunes it.
- [ ] **"Két kocka kimenetei" table action** in the editor (inserts a normal 6×6 `Block::Table`).
- [ ] **Tree:**
  - a clickable preview (the node hit regions exist);
  - a form field for a leaf's own `result`;
  - a hint in the form when the probabilities under a node do not sum to 1;
  - better text than "vég" for a leaf in the copy ("levél" or "végpont");
  - an edge label that sits slightly off its line in the `tree_words_decimal_points` snapshot.
- [ ] **Number line:** labels of close marked points can overlap (no collision handling).
- [ ] **Legacy-corpus freeze** of the new kinds and options (tree, solids, Venn layouts, number line points): run
  the `freeze_if_requested` hooks with `HM_DIAGRAMS_FREEZE=1` and commit `tests/legacy/*.json`.
- [ ] **Proptests:** the new ones (solids, tree, Venn, number line) should also run the SVG lint and use extreme
  values (1e300, very thin aspect ratios).
- [ ] **Export-gate fixtures** for the new Venn layouts, number-line rows and points, and solids.

### Captions and figure rows (A.10)
- [ ] **Row spacing control** for the teacher (today the 4 mm default or an imported `gapMm`), and per-item width.
- [ ] **Editor click test in a real browser.** `figure` is no longer an atom node. Check that clicking the image
  still gives a NodeSelection (toolbar, resize handle). Check that arrowing into an empty caption shows the caret
  at once. Only headless tests cover this today.
- [ ] **The editor drops empty figure rows.** Rust and ts-rs accept `figureRow` with 0 or 7+ items; the
  ProseMirror schema rejects an empty row on load.
- [ ] **Word output opened in real Word** (captions with OMML, row tables). It is only checked structurally.
- [ ] **Exam import parses rows correctly:** `drop_dangling_refs` in `crates/app/src/erettsegi.rs` misreads a row
  line `![](asset:a) ![](asset:b)` and drops it. Latent: the importer prompt does not produce rows today.

### Geometry (Phase 2)
- [ ] One IPC call that returns render + hit regions + frame (three calls per edit today; also keeps them in step).
- [ ] Roving tabindex in the preview (up to ~180 tab stops per figure today).
- [ ] Studio component tests for GeometryForm/DiagramStudio paths (conversion, dirty tracking).
- [ ] "Undo" for preset buttons that replace a construction (only a warning hint today).

## Track B.4 — topic tree (finished 2026-12-09; these are the leftovers)
- [ ] Guess the import's main topic (NAT branch) from the file name / first heading instead of the fixed "Algebra"
  default (`ImportDialog.svelte` `branch`; could run `preview_topic_path` per branch and pick the one with an
  existing match). Today the teacher must pick it before saving.
- [ ] A file topic such as "Halmazok, logika, százalékszámítás" matches no NAT subtopic (similarity 0.53 < 0.6), so
  it becomes its own node under the root. Consider splitting comma lists or a lower threshold for the file topic;
  tune on the real corpus (`topics::SIMILAR_MIN`, `SYNONYMS`).
- [ ] Heading detection has only been tested on generated .docx files; run it over the teacher's zip and record
  false positives/negatives (`docx_import::heading_shape`, `is_sheet_title`).
- [ ] Topic picker on the "Új feladat" form (it is still a stub); today topics are edited in the bank card details.
- [ ] 2560 × 1080 screenshots of the Témakörök settings page (only 1280 × 720 and 1600 wide were taken).
- [ ] Settings page: grade hint (`grade_hint`) is stored but not editable or shown.
- [ ] Undo journal snapshots the whole branch per edit; fine for hundreds of nodes, revisit if trees get large.

## Track C — text wrap (finished 2026-12-10; these are the leftovers)
- [ ] **Drag a figure to the left/right edge to wrap it** (ADR-026 §1). Figures can only be dragged vertically
  between blocks today (ProseMirror's own drag), so there is nothing to snap. Needs a horizontal drag handle with a
  ghost of the wrapped layout first. Files: `apps/desktop/src/lib/editor/tiptap/figure-node.ts`.
- [ ] **Editor split can differ from print in borderline cases.** Whether a figure wraps is decided in mm (always as
  in print), but the beside/below split uses screen heights: the paper font is 17,5 px at any sheet width, print is
  11 pt on A4. A block near the slack limit can land differently. Fix: measure at print scale, or ask the backend for
  its split. Files: `apps/desktop/src/lib/editor/wrap-dom.ts`.
- [ ] **Wrap a `figureRow` as a whole** (ADR-026 §6). No data model yet: only `figure` has `wrap`; a row has no width.
- [ ] **Line-level wrap (Option 1, *meander*)** as a quality upgrade; the data model and UX would not change.
- [ ] The toolbar of a selected wrapped figure covers the text below it until it is deselected.
- [ ] Unwrapped figures render at an absolute 96 dpi size in the editor; only wrapped ones follow the sheet scale.
- [ ] Out-of-range `widthMm` (under 25 mm, e.g. from an import) is replaced by the stored width in the editor but
  used as is in print, so the editor may call a figure too wide that print wraps (`figure-schema.ts`
  `figureWidthMm` vs `typst_markup::seq`). Share one width-sanitizing rule.
- [ ] A first paragraph beside the figure taller than a page cannot break (the region is unbreakable).
- [ ] Importer: `floating_side` compares `posOffset` with 60 mm whatever `relativeFrom` is (a page-relative offset
  includes the margin).
- [ ] Word: a captioned wrapped figure (floating table) directly followed by a table gives two adjacent tables; Word
  may join them. Add a spacer paragraph.
- [ ] Wrapped figures in Word only checked structurally (and by re-import), not opened in real Word.

## Track D — answer spaces v2 (finished 2026-12-10; these are the leftovers)
- [ ] Deterministic recomputation of answer keys for AI variants (box-plot five numbers from the stats data, table
  cells from trigonometry / the family verifier); `solution_spec` re-derived for kinds that support it. Today a
  variant drops every answer key and the teacher fills them in again.
- [ ] Figure work areas are not handed to the AI at all: a blank number line or coordinate grid keeps the original's
  range on a variant.
- [ ] Merged header cells in fill-in tables (plan §5 "merged headers").
- [ ] Diagram Studio "kitöltendő" mode inside the Studio itself: today the picker offers six blank presets (Venn 2/3,
  number line, coordinate system, graph vertices, chart axes) and opens the Studio on them.
- [ ] Box-plot axis taken from the task's data (ADR-027 §3); today the teacher types start / end / step.
- [ ] Demo mode: the blank graph and chart presets preview as the fixed sample picture (the demo renderer has no
  graph/chart drawing); the real backend is fine.
- [ ] I/H key is all-or-nothing (`boolean[] | null`): the first click fills the other statements with Igaz.
- [ ] Direct manipulation (drag to resize) of the new spaces on the paper preview.
- [ ] Box-plot axis with a value above 9999 or a very fine step crowds the tick labels (labels every 2nd/5th tick
  only by count, not by text width).
- [ ] Word: the I/H key is a bordered run (Word has no circled run); the letter box is a bordered run, not a fixed
  square. Check both in real Word.
- [ ] Packs (`*.hahnpack.zip`) do not carry answer spaces yet, so the new kinds are sheet-only.

## Tracks not started
(none in the 2026-12-08 plan)
