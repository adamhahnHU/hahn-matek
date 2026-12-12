# Backlog — deferred work (must not be lost)

Items that were consciously left out of a finished milestone. Each one names where it comes from, what is missing
and where to start. When an item is done, delete it here in the same commit (the commit message is the record).
Status of the plan itself: `docs/plans/2026-12-08-figure-engine-expansion-plan.md` (§ Status).

## „Ábra fotóról” (ADR-031, 2026-12-12)
- [ ] Try the redraw on real photos and screenshots with the real model (which kinds work, which need a better
  prompt); the tests only use a mocked model. Adam's three samples (GeoGebra graphs, one line, 3-set Venn) first.
- [ ] Function graphs have no colour in the spec: coloured originals become line styles. Add a colour field if the
  teacher wants the colours kept.
- [ ] Waiting placeholders are forgotten on restart and only one waits at a time (a second one closes the first).
- [ ] Only the first photo of an album is taken; offer "the whole album as a figure row" if it is asked for.
- [ ] The bot could say on `/start` or in its help text that a waiting placeholder takes the next photo.

## Word import AI review (ADR-029, 2026-12-11)
- [ ] Regenerate native figures from images: for `figure_hints` (`native_kind`), offer "Újrarajzolás a programmal" in
  the staging card — a vision call over the image that fills the kind's `DiagramSpec` (reuse `hm_ai::exam_import`
  call/repair; validate with the figure checkers of `hm_math_core::verify::figures`). Today the hint is advisory only.
  `hm_ai::figure_redraw::redraw_figure` (ADR-031) already redraws one figure image, and every picture has an
  „Átrajzolás szerkeszthető ábrává” button; what is missing is doing it in the staging card for hinted figures.
- [ ] Split pieces whose new label is source-coded (`4/050528/9.)`): resolve `exam_ref` like the coded parser does
  (`hm_store::exam_ref::resolve` + the file's level hint) and strip the label from the statement text.
- [ ] Section headings / theory blocks glued to a problem (research note §2 P1 7–8): add a `heading` / `theory` op
  to the edit plan once the content model has a theory kind.
- [ ] Run the review in `hahn-matek-cli import-word` behind a `--ai-review` flag (needs the CLI to load AI settings).
- [ ] Settings switch to turn the review off, if the teacher asks for one (the command already takes
  `ai_review: false`). Today it is on whenever a Fast-tier key exists.
- [ ] Progress text while the review runs (the dialog shows "A fájl beolvasása…" for the whole call).
- [ ] Measure on the private corpus: how many of the 85 `.docx` trigger a call, average tokens, merge precision.

## Word import figures, tables, drawings, typed formulas (ADR-030, 2026-12-11)
- [ ] Metafiles: clipping (`INTERSECTCLIPRECT`, `SELECTCLIPPATH`), regions (`FILLRGN`/`PAINTRGN`), `POLYDRAW`,
  pattern/hatched brushes (approximated by their colour) and EMF+-only files (no GDI fallback) are not interpreted;
  such pictures are marked "not every detail" or become the placeholder. Check with the teacher's real Excel pastes.
- [x] SVGs converted from metafiles that hold bitmaps embed PNG `data:` URLs: `resvg` now has `raster-images`, so
  the `.docx` writer's PNG fallback keeps the bitmap part (2026-12-11).
- [ ] Converted Word drawings are static SVG pictures; offer "convert to a Diagram Studio figure" for simple ones
  (triangles, coordinate grids drawn line by line) so they become editable.
- [ ] Shapes anchored to different paragraphs of one figure (labels in separate text boxes) become separate
  pictures; only drawings within one paragraph are merged. Page/margin-relative anchors use raw offsets.
- [ ] VML path formulas (`@n`, `v:formulas`) and `ae`/`al` arcs are skipped (only known `o:spt` geometries are drawn
  instead); DrawingML presets beyond the common set (arcs, block arrows, stars, callouts) are skipped.
- [ ] Text-box text inside drawings is plain text (maths in a text box loses its layout).
- [ ] Data tables: vertically merged cells (`vMerge`) are left empty instead of spanning; cell shading/answer
  colours (gap analysis P2/15) are not kept; pictures in data cells are moved after the table (editor cells hold
  paragraphs only).
- [ ] Typed formulas: only `_`/`^`/script runs/Unicode scripts trigger detection; operator-dense text without scripts
  (`(3x-4)–(6x–7)=0`) is still text (gap analysis P2/11 second half).
- [ ] A drawing in the text before the first problem is dropped together with that text (only the generic preamble
  notice is shown).

## UX layout review (2026-12-10, demo mode at 1280 × 720)
Layout only (visual design comes later). Settings stay technical on purpose: the teacher's family member runs them.
Quick wins:
- [ ] Remove duplicate actions: "Összeállítás kérés alapján" (pane header + empty sheet), "+ Üres feladat
  hozzáadása" (empty sheet + bottom bar), "+ Ábra" / "+ Kép" under the task vs "Kép" in the text toolbar, "Kész" vs
  "Szerkesztés befejezése", "Képlet" / "Kiemelt képlet" / "Jelek".
- [ ] Figure toolbar: one compact row that never covers the task's answer bar (today 3 rows, 12 controls).
- [ ] Task controls (Fel, Le, Válaszhely, Részfeladatonként, Szerkesztés, + Ábra, + Kép, Másik változat, Törlés) only
  on the active task; others show just "Szerkesztés".
Medium:
- [ ] Sheet height on a laptop: fold the sheet details card (Cím, Típus, Altéma, Dátum, Válaszhely) into a one-line
  summary; one-row bottom action bar (only ~170 px of paper shows on an empty sheet at 720 px).
- [ ] Figure gallery (Diagram Studio): a flat grid of the nine kinds, presets on the next step (today one card per
  category row, nine screens of scrolling).
- [ ] Answer-space picker: two groups ("Hely a válasznak" / "Kitöltendő"), opened in place or as a side panel instead
  of an upward popup whose top is clipped.
Larger:
- [ ] Feladatbank: filters and topic tree beside or instead of the list (both open push the list off screen); "Új
  feladat / Duplikátumok / Importálás" into one "Feladatbank kezelése" menu.

## Track A — figure engine (finished 2026-12-09; these are the leftovers)

### AI variants (A.9 / A.10)
- [ ] **Whole-figure variants on real models (ADR-032):** the tests use a mocked model. Try Számok cseréje and Új
  szöveges keret és számok on real problems of every kind and tune `keep_rule` / the story prompt where the model
  drifts.
- [ ] **Figure numbers the statement never quotes** are not checked against the new version (`check_figure_text`
  only checks numbers the original statement quoted from the figure).
- [ ] **Geometry leaves** expose free-point positions but not object parameters (a circle's radius, a polygon's
  side); in Számok cseréje those follow only through the free points.
- [ ] **Question-type check beyond the figure and the sub-parts:** compare the asked quantity per sub-part (for
  example with a cheap second call) if story-mode versions still drift.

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
- [ ] **Venn: general nesting `nested(child, parent)`** (today only B ⊂ A and C ⊂ B ⊂ A).
- [ ] **"Két kocka kimenetei" table action** in the editor (inserts a normal 6×6 `Block::Table`).
- [ ] **Tree:**
  - a clickable preview (the node hit regions exist);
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
- [ ] **Word output opened in real Word** (captions with OMML, row tables). It is only checked structurally.
- [ ] Exam import: a line mixing `diagram:` and `asset:` images can make one `![…](asset:…)` match span both
  (`erettsegi::drop_dangling_refs`; the importer only writes `asset:` today).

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
- [ ] A first paragraph beside the figure taller than a page cannot break (the region is unbreakable).
- [ ] Wrapped figures in Word only checked structurally (and by re-import), not opened in real Word.
- [ ] Importer: a page-relative picture offset assumes Word's 25 mm left margin and a 160 mm text width instead of
  reading the section's `w:pgMar` / `w:pgSz` (`docx_import::floating_side`).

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
