# ADR-017 — AI variant contract: one structured call, exact leaf schemas, recomputable numeric checks

- Status: Accepted
- Date: 2026-11-30
- Spec: §5.6 Pipeline A, Addendum B, INV-01, INV-06; amends ADR-007 (verification) and ADR-009 (router)

## Context (evidence from live calls, 2026-11-30)
The teacher reported that „Másik változat” rarely produced a new version and that even simple problems came back
amber („Kézi ellenőrzés javasolt”). Live runs of the Phase 3 pipeline through the `hm-app` service layer
(`crates/app/tests/live_ai.rs`, 6 corpus problems) reproduced it: `gemini-4-hydrogen` 0/6 verified (4 hard
`ai_bad_response`, 2 amber `generic`), figures never updated; `deepseek-v4-pro` 5/6 verified but 76–163 s per
problem; both dropped the answer space. Causes:

1. **Free-form objects in the response schema.** Stage 1 `params: {"type":"object"}` and stage 2 diagram
   `spec: {"type":"object"}` cannot be expressed in Gemini's `responseSchema`; the adapter fell back to
   `responseJsonSchema`, and Gemini then answers such a property with `{}` (reproduced with a minimal schema). Empty
   params fail the family's local schema (repair retry → `bad_response`) and empty diagram specs make every figure
   „nem frissült”.
2. **One family per problem.** Real problems are multi-part (a/b/c), mix computations, or are word problems with
   several asked quantities. They were classified `generic` → `Verdict::Unverifiable` → amber for nearly everything.
3. **Two round trips per attempt** (stage 1 analysis + stage 2 mutation, both thinking MEDIUM) doubled latency and
   cost, and the analysis could not see the editable figure/answer-space data.
4. **Content not carried along:** the task's answer space (value table x values, coordinate ranges, unit) was dropped
   (`answer: None`), figure print widths were lost in the Markdown round trip, and LaTeX written with single
   backslashes inside JSON strings (`"\frac"` = form feed + `rac`, `"\text"` = TAB + `ext`, `"\cdot"` = invalid
   escape) either corrupted formulas silently or made the whole answer unparsable.

## Decision
### 1. One call per attempt — understand, plan, write, prove
The variant request (`Task::GroupBMutation`, thinking MEDIUM) returns one JSON object, fields in reasoning order:
`analysis {skill, nice_numbers, plan}` → `original` (family + params of the original) → `statement_md` → `figures`
→ `answer_spaces` → `solution_md` → `final_answers [{label, value}]` → `checks [{relation, answer}]` →
`family_data` (family + params + claimed solution of the variant). The system prompt (stable per mode, implicit
prefix caching) asks the model to reason about the problem's *intent* and to choose numbers backwards from a clean
result (Pythagorean triples, integer roots, special angles, exact division, whole counts).

### 2. Schemas every vendor honours
- **Families** are a discriminated `anyOf` of closed objects (`family` is a one-value `enum`), so `params` and
  `claimed_solution` have their exact per-family shape. Gemini `responseSchema` and DeepSeek strict
  `response_format: json_schema` both honour it (verified live). From attempt 2 on, the union is narrowed to the
  family chosen in attempt 1 (family lock, ADR-007).
- **Figures and the answer spaces** (every `AnswerBlock` with problem data: value table, coordinate ranges,
  short-answer unit; ADR-019) are flattened into their changeable *leaves* (`sides.0`, `side_labels.2`,
  `functions.0.family.m`, `region_texts.ab`, `values.3`, `x_max` …) with exact types; structural keys (`kind`,
  `template`, `type`, `shape`, `altitude`/`median`/`bisector`, `set_count`, `label_every`, `shaded`, `blank_labels`)
  and booleans are never handed to the model. The answer is merged onto a copy of the original, so a figure keeps
  its kind and structure by construction. No free-form object remains anywhere in the schema.
- Every schema is closed (`additionalProperties: false`, all properties required), i.e. expressible in Gemini's
  OpenAPI subset, OpenAI/DeepSeek `strict` mode and Anthropic `output_config.format`.

### 3. General recomputation channel (`hm_math_core::verify::checks`)
`checks` are relations between concrete numbers (`\sqrt{50^2-14^2}=48`, `\frac{11\cdot 8}{2}=44`,
`2\cdot 3^2-5\cdot 3-3=0`, chains, `\approx` with a rounded decimal). `evaluate_checks` recomputes each one exactly
(`BigRational`; `f64` with explicit tolerances only for irrational values) and decides coverage of every final answer
(a true chain with a computed link equal to the answer, or a true check tagged with the answer containing the
substituted value; non-numeric answers need a true tagged check). `verify_variant` = family verifier (if the family
is known) + checks:
- false / unreadable check, family failure, family change, identical statement, undrawable figure, missing figure
  reference → `Fail`, English details fed back (max 3 attempts);
- every check true and every final answer covered → **verified**, also for `generic` — each answer was recomputed
  from numbers, which satisfies „never trust a model-claimed answer — recompute it”;
- only missing evidence (`answer_unchecked`, `no_final_answers`) → one more attempt, then amber with
  „Nem minden végeredményt sikerült géppel újraszámolni, kézi ellenőrzés javasolt.”

Coverage also accepts answers equal to a value of the claimed solution when a *known* family verifier passed (it
recomputed them, e.g. median/modes of `statistics_dataset`). Checks and answer values that pack several relations
into one string with `;` are split at the top level (points such as `(2{,}5; 0)` stay whole).

### 4. One parsing path
`hm_ai::schema::parse_model_json` is used by every JSON-returning path (router `complete`, tool-call arguments):
strip fences/prose → `repair_json_text` (invalid escapes doubled; `\b \f \n \r \t` + a known LaTeX command name
doubled; `\n` only inside `$…$` or `$`-free strings) → `serde_json` → `repair_latex_controls` on the parsed value
(control character + known command → backslash, over-escaped `\\frac` → `\frac`) → local `jsonschema` validation →
one repair retry with the errors → `bad_response`. The prompt also states the escaping rule explicitly. Further
deterministic clean-ups seen live: a literal `\n` that does not start a LaTeX command becomes a line break (Gemini
doubled every backslash once the escaping rule was added); undeclared top-level keys of a closed schema are dropped
before validation (`deepseek-flash` adds empty `"figures": {}`); `hm_ai::markdown::tidy` joins sub-part lines a model
separated with blank lines (OCR printed „a) a) a)”).

### 5. Vendor knobs
- Gemini: `thinkingLevel` explicit per task (unchanged), `responseSchema` now always applicable.
- DeepSeek (`api.deepseek.com/models` lists effort levels `low`/`high`/`max`): `reasoning_effort` is sent for every
  `deepseek-*` model, mapped Low → `low`, Medium/High → `high`; `reasoning_content` is never parsed as the answer;
  strict `json_schema` is used (DeepSeek accepts it, including `anyOf`).

### 6. Observability
`hm_ai::debug::DebugLog` — in-memory ring buffer (200 records) of every round trip: time, task, provider, model,
thinking level, duration, outcome code, vendor token counts (input / output / thinking / cached), prompt id
(`variant.numbers_only.v2`), pipeline attempt, truncated user text (4 000 chars), truncated answer (20 kB) and parsed
JSON. Never keys, headers or image bytes. Exposed as `ai_debug_log` / `ai_debug_clear` (service + dev bridge).

## Results (live, 2026-11-30, same harness)
`gemini-4-hydrogen`: 16/16 corpus problems verified with numbers-only (15 on the first attempt), 4/4 story variants,
whole-sheet version 5/5 with balanced parity; 8–20 s and ≈ 12.8k input tokens per variant. `deepseek-v4-pro`: 6/6
verified, 24–45 s typical. See the final report of the AI-track session for the full matrix.

## Consequences
- A typical variant costs one call (≈ 45 % fewer tokens than stage 1 + stage 2) and comes back verified when the
  numbers add up; figures, answer space and solution move in lockstep with the statement.
- Adding a family is still worthwhile (invariant preservation, completeness of solution sets), but no longer needed
  for a problem to be verifiable.
- The checks are evidence chosen by the model; they prove the stated answers are consistent with the stated data,
  not that the model answered the right question. The family verifier and the teacher's review remain the guard for
  that; amber copy stays honest about missing evidence.

## Addendum (2026-12-11): offering only plausible families
A teacher measured 13 065 input tokens for a variant of "Igaz vagy hamis? 2 + 2 = 6". About 20k of the ~33k
characters sent were the answer schema: every family's parameter and solution schema appears twice (`original`,
`family_data`), plus the catalogue line. `candidate_families` (pipeline.rs) now drops families whose markers do not
occur in the statement or original solution (an unknown inside math next to a relation for equations, `\sqrt`, `\log`,
"sorozat", "háromszög", solid names, "valószínűség", statistics words, figure kinds…). `generic` is always offered.
The filter is permissive on purpose: dropping the right family by mistake only means the variant is proven through
the recomputed checks (still green when they cover every answer). The trivial problem now sends `generic` only
(schema > 5× smaller, ≈ 6k input tokens instead of 13k); equation problems keep their equation families.

AI-written Markdown-math also goes through `markdown::repair_math` (inside `tidy`, now also for model solutions):
`\( \)` / `\[ \]` become `$` / `$$`, and a doubled backslash before a command inside math (`\\frac`, JSON
over-escaping) is undone, so such a formula no longer stays raw, unusable text.
