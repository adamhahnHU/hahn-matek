# ADR-020 — Érettségi PDF import with the official scoring guide (javítási-értékelési útmutató)

Status: accepted (2026-11-30, track E)

## Context
The Oktatási Hivatal publishes every written exam as two PDFs: the *feladatlap* (tasks only) and the
*javítási-értékelési útmutató* (official solutions as point tables). Teachers want both in the bank, and when an
official solution exists the app must never replace it by an AI-written one. The import must be uniform with the rest
of the bank (Markdown-math → normalized documents, Hungarian notation, the pack importer's dedup rules).

Findings on the 2026 May középszint sample (24 + 13 pages):
- The PDF **text layer is lossy for math** (MathType/Symbol glyphs vanish: `(180 – 45 – 70 =) 65°` extracts as
  `(180 – 45 – 70 ) 65`, fractions split over lines). A text-only pipeline cannot be "top notch". The reliable reader
  is a **vision model over rendered page images**. The text layer is not used at all (it would only add a second,
  contradicting source for math; printed Hungarian prose is read flawlessly from the image).
- Feladatlap pages: cover, "Fontos tudnivalók", task pages, point summary page, blank "Név… osztály…" pages, part II
  cover. Tasks are framed by grey point boxes; answer boxes carry labels (`B =`, `A másik befogó hossza … cm.`).
- Útmutató: 2–3 pages of general grading rules (once per exam), then per task a 3-column table
  (step | points | italic note), sub-part headers (`13. a) első megoldás`), `Összesen: N pont`, double rules between
  *gondolati egységek*, `Megjegyzés:` paragraphs, figures inside cells, a `Forrásjegyzék` at the end.

## Decisions

### Data model (hm-store)
- `ScoringGuide { parts: Vec<GuidePart>, notes_md: Vec<String> }`,
  `GuidePart { label: Option<String> /* "a)" */, solutions: Vec<GuideSolution>, total_points: u32 }`,
  `GuideSolution { title: Option<String> /* "első megoldás" */, rows: Vec<GuideRow>, remarks_md: Vec<String> }`,
  `GuideRow { content_md, points: Option<u32>, points_text /* verbatim "1-1 pont", "1 pont*" */, note_md: Option<String>,
  unit_break: bool /* a double rule starts a new gondolati egység */ }`.
  All `*_md` fields are Markdown-math (ADR-006 dialect) normalized through `hm_math_core::normalize_text`
  (Hungarian notation) when the guide is saved; figures inside rows are `![…](asset:<figure id>)` references to the
  problem's own `diagrams` (same id space as the statement; ids of guide figures start with `ut-`).
- `SolutionOrigin { Official, Ai, Teacher }`. `Problem`, `ProblemInput` and `SheetItem` get
  `scoring_guide: Option<ScoringGuide>` and `solution_origin: Option<SolutionOrigin>` (`#[serde(default)]`, so older
  documents and packs read unchanged). Sheet items copy both (snapshot semantics like `solution_doc`). Variants
  generated from an official item never inherit the guide (numbers change): they get `solution_origin = ai`.
- `solution_doc` is still filled with a readable flattened version of the guide (search, older views, Word import
  round-trips), but **the guide is authoritative for rendering** wherever it exists.
- Migration `0004_scoring_guide.sql` (0003 is reserved by a parallel track): `problems.scoring_guide TEXT NULL` (JSON),
  `problems.solution_origin TEXT NULL CHECK (…)`, `sources.grading_notes_md TEXT NULL` (the útmutató's general
  "Fontos tudnivalók", stored once per exam source, not per problem).
- Problem Pack v1 gains optional `scoring_guide` + `solution_origin` per line and `grading_notes_md` on the source
  (backward compatible; `docs/schemas/hahnpack-v1.schema.json`). Pack assets referenced from guide rows
  (`![](assets/x.png)`) are imported like statement assets.

### Pipeline (hm-export → hm-ai → hm-app)
1. **Rasterize** with what we already ship: `hm_export::pdf_raster` compiles a one-image Typst document
   (`image(pdf, page: n)`, Typst embeds `hayro`) and renders it with `typst-render`; page count via `hayro-syntax`.
   No new native dependency, no external process. Crops are cut from the rendered page and trimmed to the ink.
2. **Index call** (one request per PDF, all pages at 72 dpi): page kinds (cover / rules / tasks / summary / blank /
   sources), exam metadata from the cover (year, session, level), and per task its exam part and page list.
   Pages without tasks are never sent again.
3. **Extraction calls**, task-batched: consecutive tasks are grouped so that a request carries at most 4 pages
   (a task that spans pages always travels with all of them), pages at 150 dpi. Feladatlap → statement Markdown-math
   (sub-parts as `a)` lines, context paragraphs between sub-parts kept), per-part official points, answer-box labels,
   figure boxes, topic suggestion (NAT 2020 branch + subtopic list given in the prompt). Útmutató → guide parts /
   alternative solutions / rows / remarks / guide figures. Notes pages → `grading_notes_md` (one call).
   Calls run up to 3 at a time. Figure boxes use the `box_2d = [ymin, xmin, ymax, xmax]` 0–1000 convention Gemini is
   trained on; the crop is padded and trimmed to ink locally.
4. **Strict JSON schema** per call (structured output), validated by the router; every string is untrusted. A local
   repair of control characters produced by unescaped LaTeX backslashes (`\frac` → form-feed + `rac`) runs on every
   string (`TODO(merge)`: replace with the shared repair from the AI-layer track).
5. **Deterministic post-processing** (hm-app): normalize all math, derive `points` from `points_text`
   (`"1-1 pont"` → the model-reported row total), checks — sum of rows per solution == `Összesen`, guide total ==
   feladatlap points, every task has a guide, every sub-part has a guide part — reported as amber review notes,
   never as failures.
6. **Prompts**: English instructions, Hungarian content, stable-first (role → notation rules → Markdown-math dialect →
   schema), per-request pages last. Rules that matter most for quality, learned on the sample: transcribe verbatim
   (no solving, no paraphrase), never transcribe grey point boxes / answer boxes / "Név… osztály…" headers as
   statement text, keep `(…=)` parenthesized intermediate results of the útmutató, multiple-choice options and
   small data tables as their own lines, decimal comma.
7. The model is the router's **Fast tier with vision** (`Task::Ocr`, thinking LOW) with a 300 s timeout for these
   calls (large structured answers). Default Gemini; DeepSeek `deepseek-flash` works as vision fallback.

### Saving = importing a pack
The review result is written as a `*.hahnpack.zip` (in memory) and loaded through the existing pack importer.
So the app, the CLI (`hahn-matek-cli import-erettsegi <feladatlap.pdf> [<útmutató.pdf>] --out x.hahnpack.zip`) and
later bulk seeding share one code path: source upsert (`erettsegi-<year>-<session>-<level>`), external ids
(`<year>-<session>-<level>-<number>`), content-hash dedup, asset copying, one transaction.

### Review UX (Hungarian)
Bank menu → *Importálás* → **Érettségi feladatsor (PDF)**: pick the feladatlap (required) and the útmutató
(optional), *Beolvasás*; progress per step ("Oldalak felismerése", "3/7. rész feldolgozása"…). Then the exam
metadata (year/session/level, editable) and the task list: rendered statement, figures, the official solution table,
a points check (green "Pontszámok egyeznek" / amber with the reason), editable topic, per-task *Kihagyás*.
*Mentés a bankba* imports the pack and shows the importer's summary sentence.

### Using the official solution
- Bank card / problem view: badge **Hivatalos megoldás**; the solution renders as the guide table
  (lépés | pont | megjegyzés), alternative solutions stacked under their heading.
- Modellmegoldás export (Typst + docx): the guide replaces the free-form solution under the bold *Megoldás* label in
  the lead's solution-sheet language (thin rules, points column right-aligned, italic notes, double rule for a new
  gondolati egység, `Összesen: N pont` row, alternative headings, `Megjegyzés:` paragraphs).
- `generate_model_solution` refuses an item with an official guide (`official_solution_exists`) unless
  `force: true`; the UI shows "Hivatalos megoldás van" and asks for confirmation before overriding.

## Consequences
- Every exam costs ~10–14 model calls (≈ 40 page images); far below a cent-level budget per exam on the Fast tier.
- Figures are raster crops (PNG, 150–200 dpi), not re-drawn parametric diagrams; teachers can replace them later.
- Textbook OCR seeding can reuse the rasterizer, batching and pack writer unchanged.
