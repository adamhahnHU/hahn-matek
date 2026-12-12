# ADR-032 — AI new versions: every figure feature, figures that change with the data, the same question type

- Status: Accepted
- Date: 2026-12-12
- Context: Adam's request (project thread "Make AI new-version generators handle figures and stay on type"):
  1. the new-version generators should be able to use every figure feature the Diagram Studio has;
  2. „Új szöveges keret és számok” may rewrite the problem more freely, but the result must stay the **same exact type
     of question** within the topic, not just any question on the topic;
  3. when a problem with a figure gets a new version, the figure must change with it, reliably for all or most kinds.
- Builds on ADR-017 (one structured call per attempt, closed schemas), ADR-021 §8 (figure policy) and ADR-031
  (type references generated from the ts-rs declarations).

## Problem

ADR-017 flattens every figure into exact typed *leaves* (`functions.0.family.m`, `series.0.values.2` …). Leaves keep
the request schema closed, but they can only change values that already exist: an array cannot grow or shrink, an
optional field cannot appear, a boolean or a tag cannot change. So a bar chart could not get a sixth day, a graph
could not get a new town, an empty Venn region could not get a number, a probability tree could not get a third
branch, and a curve through points was not touched at all (`figure_policy` kept it static). In story mode the prompt
only asked for "the same topic and difficulty", which let the model write a different question on the same topic.

## Decision

### §1 Two edit levels per figure (`hm_ai::variant_figure`)
- **Leaves** (ADR-017, unchanged): the figure's numbers and labels as exact typed values.
- **Whole figure**: the model returns the *complete* figure as **JSON text** (`{"type": "string"}` in the schema)
  following the kind's TypeScript type reference, which is generated at run time from the ts-rs declarations
  (`figure_redraw::kind_reference`, ADR-031), so the prompt cannot drift from `hm_diagrams`. The reference is sent
  once per kind, not once per figure.
- A string keeps the request schema closed. A free-form `{"type": "object"}` would downgrade the whole request on
  every provider (ADR-017: Gemini answers `{}`, OpenAI strict mode falls back to `json_object`).
- Which level a figure gets:

  | kind | Számok cseréje | Új szöveges keret és számok |
  |---|---|---|
  | triangle, shape (solids) | leaves | leaves |
  | chart, graph | whole | whole |
  | coordinate, venn, number_line, geometry, tree | leaves | whole |

  Triangles and solids are fully described by their numbers. Charts and graphs need the whole figure even when only
  the numbers change, because the data decide how many bars or vertices there are. The rest need the whole figure only
  when the story changes.
- Applying a whole figure is forgiving: a fenced or bare object is accepted, missing top-level fields are taken from
  the original, the kind is forced to the original's, and decimal points in labels become decimal commas. The result
  must deserialize into `DiagramSpec` and draw; otherwise the attempt fails with `diagram_mismatch` and the error goes
  back to the model (ADR-017 retry).

### §2 Same question type, checked
- **Prompt:** the story mode prompt (`MODE_STORY_AND_NUMBERS`, prompt version `v3`) now says what may change
  (context, names, objects, units, sentences, numbers) and what must not (the kinds of given data, the asked quantity
  and its form in every sub-part, the method and its number of steps, the sub-parts, the answer format, the
  difficulty, the family), with wrong and right examples. The model's `analysis` gets a required `question_type`
  field, written before the version, which the prompt tells it to compare its version against.
- **Figure structure** (`structure_signature` per kind): the function types of a coordinate plot, the Venn set count,
  layout and shading, the number-line interval and point counts and blanks, the chart type, series count, blank and
  data fields used, the graph's directedness and blank, the geometry object shapes (annotations excluded), the tree's
  depth and product setting. A whole figure whose signature differs from the original's fails with
  `figure_structure_changed` (*„Az új változat ábrája más típusú feladatot mutat…”*). New numbers, labels, extra
  categories, vertices or tree branches are allowed.
- **Sub-parts:** a version with a different number of sub-parts (a), b) …) fails with `subparts_changed`, in both
  modes.

### §3 Policy changes
- A coordinate curve through points is **dynamic** now: it follows the new data like every other kind. No parametric
  kind is static any more; `FigurePolicy::Static` stays for kinds added later without a checker (ADR-021 §8).
- Geometry leaves also expose the position parameters of free points (`points.i.def.x/y/t/r/angle_deg/…`) so the
  drawing can follow new lengths in Számok cseréje; the construction stays. Positions are not part of the
  figure-vs-statement number check (only labels are).

## Consequences
- The prompt is longer for whole figures (one type reference per kind, a few hundred tokens each).
- The figure-vs-statement check (`check_figure_text`) still only checks numbers that the original statement quoted
  from the figure; a figure number the statement never mentions is not checked.
- Tests: `crates/ai/tests/variant_figures.rs` runs all nine kinds in both modes through the real verifier and renderer
  with a mocked model, plus growing figures, a rejected chart-type change, broken figure text followed by a good
  answer, and a dropped sub-part.
