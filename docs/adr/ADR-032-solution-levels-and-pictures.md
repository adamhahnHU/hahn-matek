# ADR-032 — Megoldás készítése: three levels, the task's pictures, Hungarian school methods

- Status: Accepted
- Date: 2026-12-12
- Context: Adam's request (project thread "Make AI solutions read images and offer three érettségi-style levels"):
  AI solutions were right on text-only tasks but often wrong on tasks with pictures, because the solver never saw the
  pictures (only parametric diagram specs were sent). The one solution style (the four-section Modellmegoldás) was
  too wordy for marking. He asked for a choice of levels, the middle one in the format of the official érettségi
  javítási-értékelési útmutató, and for every solution to follow Hungarian school methods, notation and wording.

## Decision

### §1 Three levels (`hm_ai::solution::SolutionLevel`)
| Level | UI label | What the teacher gets |
|---|---|---|
| `brief` | **Megoldókulcs** | one line per sub-question: the result, and its points when the model's points add up to the task's |
| `grading` | **Javítási útmutató** | the útmutató layout: per sub-question a 3-column table (step · points · italic note), alternative solutions as „I. megoldás”, „II. megoldás”, „Megjegyzés:” paragraphs, „Összesen: N pont” |
| `detailed` | **Részletes megoldás** | the existing four-section Modellmegoldás (unchanged layout) |

- „Megoldás készítése” (one task, or all missing ones) first shows an inline choice of the three; it opens on the
  level used last (`localStorage` `hm.solutionLevel`, first time: Javítási útmutató). Esc / Mégse closes it.
- `generate_model_solution { item, force?, level? }`; a missing `level` means `detailed`, so older callers keep
  their behaviour. The result gained `notes_hu: string[]` (shown as warning toasts).
- Every level writes `SheetItem.solution_doc`. The structured `ScoringGuide` (ADR-020) stays reserved for the
  official útmutató: the app treats it as „Hivatalos megoldás” everywhere (labels, dedup, the override question), so
  an AI guide must not be stored there. The table is plain Tiptap content and stays editable.

### §2 What makes the middle level work (research, 2026-12)
Taken from the „Fontos tudnivalók” of the Oktatási Hivatal's mathematics útmutatók (e.g. 2022 május, középszint)
and their layout:
- steps are small, 1–2 points each (never more than 3), with the points in their own column (`1-1 pont` for two);
- notes say when a point is still earned („Ez a pont akkor is jár, ha…”) and what an equivalent method gets;
- a calculation error loses only that step; correct continuation with the wrong value (következetes
  továbbszámolás) keeps the later points unless the task became essentially simpler; a conceptual error (elvi hiba)
  loses the points of that gondolati egység; parenthesised remarks and units are not required for the points;
- alternative methods are separate „I./II. megoldás” tables worth the same total; reasonable rounding and
  percentages for probabilities are accepted; a measured figure is not a proof.
The grading prompt carries these rules. The points are checked in code: rows must add up to their part, parts to
the task's points. A guide that does not add up gets one corrective call with the error; if it is still off it is
kept and the teacher gets a note („A megoldásban kiosztott pontok összege (6 pont) eltér a feladat
pontszámától (5 pont)…”). Part totals are aligned to their rows only when every alternative agrees.

### §3 Pictures
- Raster figures of the task (`Figure::Asset`, not the `ut-…` pictures of an imported official solution) are sent
  with the statement, in the order the statement shows them, at most 6. Each image follows a text part
  `PICTURE asset:<id>`, matching the statement's `![…](asset:<id>)`.
- The bytes go through the same path as the figure redraw (ADR-031 / PR 10): `hm_export::picture_for_vision`
  (EMF/WMF/… to raster) then `hm_capture::enhance::ai_view` (colour, long edge 1280–2048 px, PNG).
- Every level's schema starts with a required `figure_reading`: the model writes down what it read from each picture
  (numbers, labels, marked angles, right angles) before solving. The prompt says figures are not to scale and the
  statement wins where they disagree.
- If no vision model can be used (no key for one, or the configured models cannot see images) the call is retried
  text-only, the prompt says the pictures are missing, and the teacher gets the note „Az AI most nem látta a
  feladat képeit…”. Unreadable picture files are reported the same way.

### §4 Hungarian school methods
A shared `HU_METHOD_RULES` block (all levels): equivalent transformations (mérlegelv) with the értelmezési
tartomány stated first, the megoldóképlet as `x_{1;2}`, diszkrimináns, ellenőrzés for non-equivalent steps,
monotonicity for exponential/log equations, `k ∈ ℤ` periods, named theorems (Pitagorasz-tétel, szinusztétel,
koszinusztétel, Thalész-tétel…), coordinate geometry, sequences, combinatorics and statistics the way Hungarian
textbooks write them, sensible rounding, and a closing „Válasz:” sentence where the task asks a question. It is
appended to the existing notation, Markdown-math and JSON rules (`prompts::NOTATION_RULES` etc.).

### §5 Code
- `crates/ai/src/solution.rs` — levels, prompts, schemas, parsing, the point check, `generate_solution`.
  `pipeline::generate_model_solution` and its schema are removed (the `ModelSolution` type stays).
- `crates/app/src/cmd_solution.rs` — the command: picture loading, the ADR-020 official-solution guard.
- `crates/app/src/convert.rs` — `solution_doc(body)`: brief lines, útmutató tables, the old four sections.
- Desktop: `SolutionLevelChoice.svelte`, `ai.svelte.ts` (`chooseSolutionLevel` / `runSolutionChoice`).

## Consequences
- Solution calls on picture tasks send images (more input tokens, Tier 2 vision model required for the full result).
- `prompts::MODEL_SOLUTION_ROLE` / `model_solution_system` are now unused; they are left in place until the parallel
  AI-generator work is merged (they sit next to code it changes) — see BACKLOG.
- The útmutató tables print with three equal columns: the exporters have no column widths for Tiptap tables yet.
