# ADR-029 — AI review pass for Word imports (token-sparing edit plans)

Status: accepted (2026-12-11)

## Context
The Word importer (ADR-012, `hm_export::docx_import`) is a deterministic parser. On clean worksheets it is fast and
exact, and it stays the primary reader (offline, INV-04). On badly built files (research note
`docs/research/2026-12-08-teacher-word-corpus-gap-analysis.md`, e.g. *12. Sorozatok összefoglalás*) it splits
silently and wrongly: sub-parts become separate problems, a statement continues in the next "problem", figures land
in a problem of their own, labels the parser does not know hide a problem start. The teacher asked for "a little AI
check" on imports, without spending tokens when the file is clean, and without throwing away the coded parser.

The érettségi PDF import (ADR-020) already has a structured-output AI pipeline (`hm_ai::exam_import`): router on the
Fast tier, strict JSON schema validated locally with one repair retry, string repair, debug log, Hungarian error
copy chosen by the frontend from stable error codes.

## Decision

### 1. Placement
`parse (coded) → triage (deterministic) → [AI edit plan for suspicious windows] → validate → apply`.
- `hm_ai::import_review` (new): the review model types, the deterministic **triage** (suspicion signals, near-duplicate
  shingles, windows and batches), the prompt + schema, the call, and index-level plan validation. Network only here.
- `hm_app::word_review` (new): converts staged problems to the review model, applies a validated plan to the Tiptap
  documents, checks the result, writes the Hungarian notes. `cmd_import` calls it with one line after the coded
  import (`import_word`, `import_word_bytes`). The CLI stays offline (no review).
- Shared with ADR-020: `exam_import::call` (router call → repaired, deserialized answer + usage), the schema builder
  helpers, `repair_strings`, `Called<T>`. Same router and settings, `Task::Ocr` (Fast tier, thinking LOW) with
  `prompt_id = "import_review"` so the debug view tells the calls apart. No new `Task` variant.

### 2. Triage decides whether to call at all
Signals per staged problem (all deterministic, computed on Markdown-math of each top-level block):

| signal | rule |
|---|---|
| `empty` | no text, no figure |
| `figure_only` | figures but (almost) no text — a detached figure |
| `fragment` | under 25 visible characters of text |
| `continuation` | first text starts with a lowercase letter or `,;:)` (and is not an `a)` sub-part label) |
| `orphan_subpart` | label or first text is a sub-part label other than `a)` (`b)`, `c,` …) |
| `embedded_label` | a later block starts with a problem label the parser missed (`4/050528/9.)`, `5. feladat`) |
| `sequence_break` | the leading number of the label is neither previous+1 nor a restart at 1 |
| `plain_math` | typed math outside formulas (`x^2`, `a_n`, `x²`, `√`, `≤`) |
| `near_duplicate` | Jaccard similarity of folded 5-character shingles ≥ 0.6 with another problem |

A file without signals makes **zero AI calls**. Otherwise each flagged problem plus one neighbour on each side forms
a window; overlapping windows merge; windows are packed greedily into batches of at most 12 000 characters (blocks
truncated to 500 characters, figures as `[FIGURE id]` placeholders with a short descriptor: kind, size, alt text — no
image bytes). At most 3 calls per file; windows beyond that are left alone and a note says so.

### 3. The model returns an edit plan, never text
Schema (all indices are the global problem indices / top-level block indices shown in the payload):
`merges [{first,last}]`, `splits [{problem, at_block}]`, `attach_figures [{figure, to_problem}]`, `subparts [problem]`,
`duplicates [{a, b, reason}]`, `figures [{figure, verdict: native|image, kind}]`, `math_spans [{problem, block, text}]`.
`kind` is one of the `hm_diagrams` kinds (`coordinate, triangle, shape, venn, number_line, chart, graph, geometry,
tree`) or `""`.

### 4. Validation and application (deterministic, in hm-app)
- **Index validation** (per call, whole plan rejected on any error): every index refers to a problem *sent in that
  call*; merges are ranges of ≤ 8 problems, disjoint; splits are inside the problem (`1 ≤ at_block < blocks`); a
  problem is not both merged and split; figure ids exist; a figure is attached at most once and only to a neighbour
  within the window; duplicate pairs are distinct.
- **Application order:** math spans (on the original block numbers) → attach figures (move the figure block and its
  `diagrams` entry; to the end of an earlier target, the start of a later one) → splits → merges → sub-part relisting
  (Markdown-math round trip of the problem, consecutive `a) b)` blocks joined into one list) → problems emptied by a
  figure move are dropped. A problem that is split may not be the source or target of a figure move (block numbers
  would shift).
- **Never lose text, never invent content:** the multiset of non-whitespace characters of the plain text of the
  whole import, and the multiset of figure references, must be identical before and after the structural edits.
  A failing relist of one problem is dropped silently (the unrelisted merge stays). A failing global check discards
  the structural part and the math spans: the coded result is kept and a Hungarian note says so (duplicate pairs and
  figure hints still apply).
- **Math spans** are the only text change: the span must occur verbatim in one text node of that block, be at most 80
  characters and contain a math character; the formula is produced by `hm_math_core::from_plain_text` (deterministic,
  normalized Hungarian notation), never by the model.
- **Duplicates** become an amber per-problem warning ("Nagyon hasonlít a(z) 7. feladatra…"). Pairs with similarity ≥
  0.9 are flagged deterministically even without AI. The bank-level duplicate check (ADR-024) is unchanged.
- **Figure classification** is advisory metadata (`StagedProblem.figure_hints`) plus an info note ("Ez az ábra
  valószínűleg újrarajzolható a programmal: számegyenes."). Nothing is redrawn in this pass.

### 5. What the teacher sees
`WordImportResult.review` (`status: clean | reviewed | rejected | skipped_no_ai | failed`, `ai_calls`, `notes_hu`,
`error: CommandError?`) and per problem `review_hu` (info lines, what the review changed) next to the existing amber
`warnings_hu`. Without a configured key the import is unchanged; when there were suspicious spots a mild note says
they were not checked. AI failures (offline, quota…) never fail the import: `status = failed`, the frontend shows the
usual error copy for `error.code`.

### 6. Settings
`AiSettings` has no per-feature switches today, so none is added: the review is on whenever a Fast-tier key exists.
The command accepts `ai_review: false` (default `true`) for callers that want the coded result only.

## Consequences
- Clean files: zero tokens, same latency as before. A typical broken sheet (1–2 windows) costs one call: ~1 100
  tokens of system prompt + schema (cacheable prefix), 1 000–4 000 tokens of payload, 150–500 output tokens (plus
  LOW thinking) — well under a cent on the Fast tier. Worst case 3 calls of ≤ ~5 000 input tokens each.
- Wrong plans cannot destroy content (character multiset), only fail to help.
- Deferred (BACKLOG): regenerating native figures from images (vision), section-heading and theory-block
  restructuring, the review in the CLI, an opt-out switch in Settings if the teacher wants one.
