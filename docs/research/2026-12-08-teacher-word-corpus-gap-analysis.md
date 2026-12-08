# Teacher Word corpus — gap analysis (2026-12-08)

Research note, not a decision record. Input: the teacher's *"Összefoglaló feladatgyűjtemény matematikából"* folder
(a zip of 105 Word files). Goal: find the problem formats, figure types and import failures our system does not handle
yet. Nothing here is implemented; each item that we take up needs its own ADR before code (CLAUDE.md).

## 1. What is in the corpus

| Folder | Files | Nature |
|---|---|---|
| `9.évfolyam` … `12.évfolyam` | 33 `.docx` + 1 `.doc` | **His own** topic sheets (témazáró practice, összefoglaló). Hand-assembled, often several older files pasted together. |
| `I A tananyagban szereplő elméleti kérdések` | 1 | A numbered list of 85 theory questions (definitions, theorems, "Hogyan…?" questions). |
| `VI. Központi mintafeladatsorok` | 7 `.docx` + 2 `.doc` | Official sample papers (OH/NKP 2004, 2017, 2024). |
| `VII. Az elmúlt évek érettségi feladatsorai` | 45 `.docx` + 17 `.doc` | Past középszint papers, 2005–2025, retyped or converted from the official PDFs. |

How the files are built (from a structural scan of every `word/document.xml`):

- **Equations:** three generations are mixed, often in the same file: Word OMML (~1 500 formulas), Equation Editor 3.0
  OLE objects (~550, `Equation.3`; some `Equation.2`/`Equation.DSMT4`), and **plain typed text** (`27x–3x²–42=0`,
  `x^2^` made with superscript runs, `cm2`).
- **Figures:** mostly pasted PNG/JPEG screenshots (GeoGebra plots, scans of textbook figures, exam figures). EMF/WMF
  charts and drawings appear in 25+ files. The 2008–2013 *idegen nyelvű* papers draw their figures with **native Word
  shapes** (VML groups, lines, text boxes as point labels, even coordinate grids drawn line by line).
- **Layout:** tab-aligned sub-parts on one line (`a) … b) … c) …`) are the norm in his sheets. Other common features:
  two-column sections, tables used for side-by-side text and figure, highlight and coloured text, and section headings
  between problems.
- **Numbering:** Word auto-numbering is mixed with typed labels in every imaginable style: `1.` `1)` `1.)` `1,` `a,`
  `a.)` `a1)` `19/2`, numbering that restarts per section, and — most importantly — **source-coded labels**:
  `**3/050528/7.)**` = "my problem 3 = érettségi 2005. május 28., problem 7" (also `4/04M1/11.)`, `3/24M/9)`, `7/17M3/12.)`).

## 2. How the current importer does (measured)

Method: `hahn-matek-cli import-word --json` (same code path as the app's `import_word_bytes` IPC command, also
checked through `dev-server`) on all 85 `.docx` files. The 20 `.doc` files need Word COM (Windows), so here they were
converted with LibreOffice as a stand-in. Output was compared against a Pandoc rendering of the same files.

What works well:

- No crashes or timeouts; the largest file takes ~70 ms.
- **MTEF decoding is excellent:** of ~550 Equation 3.0 objects, 1 failed. OMML conversion and normalization are solid.
- Official papers from 2013 on split cleanly (17–19 problems, points captured on ~70 %).

What does not (totals over the 85 `.docx`):

| Symptom | Count | Example |
|---|---|---|
| Tables flattened to one cell per line | all 24 files with tables (0 table nodes produced) | the normal form / place value exercise becomes 60 loose lines |
| Inline sub-parts not split (`b)`, `c,` inside the paragraph of `a)`) | ~980 | `4)` → one sub-part containing `P(…) b) A(…) c) …` |
| Section headings glued to the end of the previous problem | ~140 | problem 44 ends with "Részhalmazok" |
| Duplicate labels (numbering restarts per section, section lost) | 306 | 9th-grade sheet: 162 problems, 108 duplicate labels |
| Plain-text math left as text (no normalization, INV-02 bypassed) | ~700 spots | `27x–3x²–42=0`, `(3x-4)²–(6x–7)²=0` |
| Source-coded labels not recognised | 137 | see P0 below |
| Native Word drawings (VML/DrawingML shapes, text boxes) | silently dropped, **no warning** | 2008/2009/2012 *id* papers: 0 figures imported |
| EMF/WMF figures | kept but cannot be shown (WebView/Typst can't render them) | statistics charts, graph-theory figures |

### P0 — silent data loss

1. **Source-coded labels (`N/YYMMDD/k.)`) are not problem starts.** In *12. Sorozatok összefoglalás* problems 1–13
   were all coded and were **dropped entirely** as "text before the first problem" (only the generic title notice
   is shown). The rest of the file became 4 problems, one of them with `points = 81`. *9. Statisztika* became
   2 problems (should be ~13). This is his main labelling style for érettségi-derived problems (129 hits in his sheets).
2. **"Text before the first problem" can be real content.** It is dropped with a one-line notice. When it is longer
   than a title it should be staged (as a theory/intro block or as problems), not discarded.
3. **Native Word drawings are discarded without a warning.** Figures drawn with shapes and text boxes (map sketches with
   labelled points P, Q, A, B; drawn coordinate grids; solids) vanish. At minimum the importer should warn *"Az
   eredeti fájlban rajzolt ábra volt, ezt nem tudtuk átvenni"* and ideally render the drawing to an image.
4. **Fill-in blanks lose their meaning.** Lines like `A ∩ B =      A ∪ B =      A \ B =` (blanks made of spaces inside
   one display equation) are collapsed into `A ∩ B = A ∪ B = A \ B =`, which reads as a chain of equalities. Text inside
   set braces loses its spaces: `{kétjegyű négyzetszámok}` → `\{kétjegyűnégyzetszámok\}` (not wrapped in `\text{}`).

### P1 — wrong structure

5. Tables → real `Table` blocks (the model already has them). Layout tables (text cell + figure cell) → paragraph +
   figure with `align`. Tables whose cells contain only images or numbers are data tables.
6. Inline sub-parts on one line → split into list items. A "drill grid" layout hint keeps them in columns (see §4).
7. Section headings (short bold/underlined lines, `I.`/`II.` roman headings) → section breaks. Keep them as the
   staged problems' `temakor_al` / `chapter_hint`, instead of gluing them to the previous problem. This also explains
   most "duplicate" labels.
8. Theory blocks (*Elmélet*, definitions, the kvartilis explanation, the vector-operation summary) get cut into fake
   problems. They need a separate "elméleti összefoglaló" kind (see §3).
9. Combined files: *2010 május* is three papers pasted together (numbering restarts at 1 three times, with repeated
   headers). Detect a restart together with a repeated title and offer to split by document.
10. Typed label variants not recognised: `1,` / `a,` (comma), `a.)`, `a1)` (nested sub-sub-parts), `19/2`, `13. a)`.

### P2 — normalization and figure fidelity

11. Plain-text math detection: run `hm_math_core::from_plain::from_plain_text` on spans that look like math
    (superscript runs, `²`, operator-dense tokens). Merge "text + equation fragment" pairs (`x` + `{}^2`, an Equation 3.0
    object used only for the exponent) into one formula.
12. Malformed OMML passes through (`{{(b}^5)}^4` — brace/parenthesis mismatch from Word). Flag for review.
13. Vector notation: his underlined letters (`a`, `b` underlined) and bold vectors should map to the canonical vector
    form (a normalizer warning fires for bold, but underlined plain-text vectors are missed).
14. EMF/WMF: convert to PNG/SVG at import time (on Windows, GDI+ can do it; or a pure-Rust EMF→SVG subset), or
    flag them as must-replace in the staging UI. Today they import "successfully" and later show nothing.
15. Highlighted problems (`w:highlight`, 9 in the probability sheet) and red/blue answer text in his tables probably
    carry meaning ("used this year", "answer key"). Keep highlight as a staging hint/tag; offer coloured
    table cells as the answer key.
16. Points written as `(2+2+4 pont)` / `(4pont)` / per sub-part: make sure per-sub-part points land on the sub-parts.

### Not verifiable here

- `.doc` through Word COM (17 papers + 1 topic sheet). On this Linux box the IPC returns `word_not_installed`, as
  designed. The LibreOffice stand-in turns every Equation 3.0 object into a WMF picture, so it says nothing about
  the Word path. Needs a run on the teacher's PC.
- The staging/review screen UI with these files (no `node_modules` in this environment; UI redesign in progress).

## 3. Problem formats the content model cannot express

Frequencies are regex hits over all 105 files (his own sheets in brackets).

| Format | Hits | What it needs |
|---|---|---|
| **Multiple choice** (*"Válassza ki… betűjelét"*, A)–E) options, sometimes "choose two", options that are **graphs**) | 201 (27) | A `choices` block: options (text/math/figure), layout (1–4 columns), correct option(s) for the key, "több helyes válasz" flag. The 2024 October paper has four coordinate-grid options A–D. |
| **True/false** (*"igaz vagy hamis"*, statements A–D, "karikázza be") | 96 (9) | A statement list with an I/H answer grid (the érettségi table form), key per statement. |
| **Inline fill-in blanks** (`A ∩ B = ___`, `\|A\| = ___`, interval results) | very common in 9th-grade sets/intervals/powers | An inline `blank` node (in text and in math) with an optional answer for the key and width. Different from the per-problem answer spaces in ADR-019. |
| **Fill-in tables** (triangle solving a, b, c, α, β, γ; three forms of an interval; normal form ↔ place value; direct/inverse proportion classification) | 25 (5) | Table cells marked "student fills"; answer values for the key (his solution tables have the answers coloured in). Some cells hold figures (mini number lines). |
| **Drill grids** (10–26 short items `a)`…`zs)` in 2–4 columns) | everywhere | A sub-part list layout attribute (`columns: 2..6`), Hungarian letters beyond `z` (`zs`), and exports that honour it. |
| **Shared stem + multi-item tasks** ("Ábrázolja… Jellemezze… Mely intervallumon…" for each of a), b), c)) | common | Questions that apply to all sub-parts (a "for each" footer) instead of copying them. |
| **Theory questions / tételek** (85-item list) and **theory summaries** before exercises | 2 files + many inline blocks | A non-problem content kind (`tipus = elmelet`), or an "info block" sheet item that is never numbered or scored. |
| **Problems that are a picture** (screenshots of another worksheet or exam: 9th-grade powers, 11th-grade vectors) | ~10 in his sheets | Import as an image-only problem and offer OCR to text through the existing vision pipeline (ADR-020 style) so it becomes editable. |
| **Data given as a list/table to process** (statistics data series, frequency tables) | stats sheets | Already covered by tables. Missing: a way to tag a table as data so the variant generator / verifier can recompute mean, median, etc. |

## 4. Figure types the diagram engine cannot draw

What the five templates cover today: functions from fixed families, a triangle, 2D quadrilaterals plus six solids, a
2–3 set Venn diagram, and a number line with 1–2 intervals. What his sheets and the papers use:

1. **Statistical charts — missing entirely.** Bar chart (incl. grouped bars for two groups), pie chart (with sector
   angles), box plot (with the official answer template: a min/Q1/median/Q3/max table plus a scaled axis to draw on),
   histogram, scatter/point chart (day vs. kg sugar), line chart. 65 hits; in every érettségi year. Needs a `Chart`
   spec driven by a data table, B&W patterns instead of colours.
2. **Graph theory (gráfok) — missing entirely.** Vertices with labels, edges, optional layout (circle, given
   positions); an "only vertices" version to draw on. 155 hits, in 53 files. He currently fakes vertex positions with
   spaced letters (`E / A D / B C`).
3. **General plane geometry construction — missing.** His geometry sheets are full of figures the templates can't make:
   trapezoids with an altitude and dimension braces, a circle with an inscribed quadrilateral, a tangent and radii, a
   regular hexagon with diagonals, composite figures (a house shape), similar triangles with a parallel cut, map
   sketches with labelled points and angles. Needs a point/segment/circle/arc/polygon/angle-mark/label scene (a small
   GeoGebra-like construction with Hungarian conventions), with the templates as presets.
4. **Coordinate geometry objects.** Lines given by equation, circles, segments, points with coordinates, polygons,
   **vectors as arrows**, shaded half-planes. Today only `y = f(x)` families are drawn.
5. **Function plot limits.** No restricted domain (`[−2; 3] → ℝ`) with filled/empty endpoint dots, no piecewise
   functions, no "graph through these points" curves (the "read off the graph" tasks use arbitrary smooth curves),
   max 3 functions (he plots up to 6 in one system), no `x ↦ c·f(x+a)+b` presets for exp.
6. **Vectors in geometry figures** (a square or hexagon with vectors a, b), parallelogram rule.
7. **Venn extensions.** A nested subset (C ⊂ A), a labelled universal set (his tasks use `U`), set names in boxes, a row
   of several small blank Venns with captions under each ("shade A ∪ B, A ∩ B, A \ B, B \ A, Ā").
8. **Solids beyond the six.** Prism (triangular/hexagonal), tetrahedron/corner pyramid, truncated solids, cross-sections,
   inscribed sphere in cone, rotation solids (forgástest: a rectangle or triangle rotated), packing (circles in a
   rectangle), nets.
9. **Probability aids.** Tree diagrams, a dice outcome grid (6×6 table), urn pictures are just images.
10. **A figure row with captions** — small multiples laid out side by side, each with a caption (used for the
    Venn row and the four graph options).

## 5. Layout and metadata worth carrying over

- **Source codes → metadata:** parse `N/YYMMDD/k` (`050528` = 2005. május 28., `04M1` = 2004 minta 1,
  `17M3`, `24M`, `1505`/`0610` = year+month) into `source_id = érettségi` + `source_ref = "2005. május 28. / 7."`. Also
  remove the code from the visible label. Then these problems can be linked to the official érettségi archive
  (Addendum A) and deduplicated against it.
- **Section headings → `temakor_al`/`chapter_hint`** (*Halmazok → Részhalmazok → Logikai szita → Intervallumok*;
  *Permutáció → Ismétlés nélküli*), which gives the bank a ready-made topic tree for his material.
- **Two-column sections** and side-by-side text/figure (figure on the right with text wrapped) are frequent. The
  export model has `two_columns` per sheet and left/center/right figure alignment, but no wrap-beside-text.
- The answer-space system (ADR-019) is already ahead of the content model: grid paper, an empty coordinate system,
  value tables, short answer boxes and blank labels on figures cover many "draw it here" tasks. Missing: an empty
  graph (vertices only), a box-plot template, and a blank Venn or number line as an answer space.

## 6. Suggested order

1. **Importer P0 fixes** (small, high value, test with fixtures cut from these files): source-coded labels + metadata,
   no silent drops (preamble, shapes), fill-in blank preservation, `\text{}` with spaces in set builders.
2. **Importer P1:** tables, inline sub-parts, section headings → topic, theory blocks, more label variants,
   combined-file split.
3. **Content model:** multiple choice, true/false, inline blank, sub-part column layout. These four cover most
   érettségi Part I and most of his 9th-grade drills. Each touches the editor, Typst and OOXML export, the answer key
   and the AI variant contract, so they need one ADR together.
4. **Diagram engine:** statistical charts, then graphs (gráf), then coordinate-geometry objects + restricted domains;
   the general construction scene last (largest).
5. **Plain-text math detection, EMF/WMF conversion** and image-only-problem OCR as import polish.

A private regression set (one short fixture per symptom above, cut from these files; not the files themselves) should
go into `crates/export/tests/` before the importer work starts. The scan scripts used for this note can be rebuilt
from the method in §2.
