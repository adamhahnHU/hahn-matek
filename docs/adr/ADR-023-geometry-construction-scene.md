# ADR-023 — Plane geometry construction scene (`geometry` kind)

Status: Accepted (2026-12-08). Part of ADR-021 (figure engine v2), Track A.4/A.5 of the expansion plan.

## Context

The teacher's geometry sheets (10. Geometria, Síkbeli számítások, Hasonlóság, Kör részei, érettségi geometry items)
need compositions the `triangle` and `shape` (2D) templates cannot make: trapezoids with altitude and diagonal, a
circle with an inscribed quadrilateral, a tangent from an external point, regular polygons with diagonals and
vectors, a triangle cut by a parallel, map sketches with bearings. The danger is building a GeoGebra clone: a general
constraint solver, free-form tools and endless edge cases.

## Decision

### 1. Object model: a construction DAG, not a constraint solver
`GeometrySpec { points, objects, schematic, blank_labels? }` (no `view`: the frame is fitted to the visible points, see Notes).

- **Points** are evaluated in list order; each one is either free or defined from earlier points/objects:
  `free(x, y)`, `midpoint(a, b)`, `on_segment(a, b, t)`, `on_circle(circle, angle)`, `intersection(o1, o2, which)`,
  `foot(p, line)`, `rotate(p, center, degrees)`, `translate(p, vector)`, `regular_polygon_vertex(center, r, n, k)`.
  A reference to a later or missing id is `unknown_reference`; a cycle is impossible by construction (forward
  references are rejected), so it needs no error code of its own. An intersection that does not exist (parallel lines,
  a line missing a circle) is `construction_failed` with the point's id, so the form can point at it.
- **Objects** reference points by id: `segment`, `ray`, `line`, `polygon`, `circle` (centre + radius or through a
  point), `arc`, `sector`, `vector`, `angle_mark` (1–3 arcs, optional label), `right_angle`, `equal_ticks`,
  `parallel_marks`, `dimension` (brace or arrow line with label), `label`, `hatch(region)`.
- **Style** per object: `main` (default), `thin`, `dashed` (auxiliary), `hidden` (construction only, not printed).
- **`schematic: true`** prints a small "Az ábra nem méretarányos." note and lets labels contradict the drawn sizes
  (most textbook figures are schematic). Metric presets (regular n-gon, given side lengths) set it to false.
- Evaluation is pure `f64` with deterministic output rounding (ADR-021 §3). Hard limits: ≤ 60 points, ≤ 120 objects.

Moving a free point updates every dependent point, which gives the "dynamic geometry" feel for the cases the teacher
needs without a solver. Things the DAG cannot express (e.g. "a triangle with sides 5, 7 and angle 40° opposite 7")
are handled by **presets that compute coordinates** in Rust and emit an ordinary scene.

### 2. Presets
Presets are Rust functions `preset(name, params) -> GeometrySpec`, each snapshot-tested, producing plain editable
scenes: trapezoid with altitude and diagonal; isosceles trapezoid with angle arcs; circle with inscribed quadrilateral
and diameter; tangent from an external point with radius and right angle; regular n-gon with diagonals; triangle cut
by a parallel; house shape; parallelogram/rhombus with diagonals; map sketch (points, bearings, distances); vector
presets (square, regular hexagon, parallelogram rule, triangle rule). After a preset is applied there is no link back
to it: the scene is just data.

### 3. Relation to the existing kinds
`triangle` and `shape` (2D) stay unchanged (golden lock). Their forms get a one-way action "Szabad szerkesztésként
folytatom" that converts the current spec into an equivalent `geometry` scene (tested: the converted scene's
snapshot is reviewed against the original). There is no conversion back.

### 4. Editing UX (Studio)
- Canvas with the live print preview; free points can be dragged with snap to a grid (toggle); dependent points
  show as not draggable.
- A side list of objects with Hungarian names ("AB szakasz", "k kör", "α szög") and **text-labelled** show/delete
  actions (SPEC §7.2: no icon-only mystery buttons).
- A toolbar of the ten most used tools, each with a text label: Pont, Szakasz, Egyenes, Sokszög, Kör, Szög jelölése,
  Derékszög, Felezőpont, Merőleges talppontja, Méretvonal. Further tools sit in a "További eszközök" menu.
- Labels are edited in place; any label can be turned into a student blank (existing `blank_labels` behaviour).
- Progressive disclosure: the form opens with the preset gallery; the full object list is folded until used.
- Hit regions (ADR-021 §6) drive selection: points, objects and labels.

### 5. AI variants
Dynamic only for **labels and dimensions** (numbers printed on the figure) once the checker exists: it compares label
numbers with the lengths and angles stated in the text. Point positions are not changed by the model. Metric presets
can be re-run with new parameters by the pipeline itself.

## Options considered

| Option | For | Against |
|---|---|---|
| **Construction DAG + presets** (chosen) | deterministic, easy to validate, small; covers the corpus | some figures need a preset rather than direct construction |
| General constraint solver (lengths, angles, tangency as constraints) | any figure from its description | large, numerically fragile, non-deterministic failures, hard to explain errors in Hungarian |
| Free drawing (lines and labels without relations) | trivial | moving one point breaks the figure; no reuse for AI variants or dimension checks |
| Embedding GeoGebra | very capable | online/large runtime, not print-clean B&W, breaks INV-04 |

## Consequences
- A new figure need usually means a new preset, not engine work.
- Error messages can name the exact point or object that failed ("A P pont nem szerkeszthető meg: a két egyenes
  párhuzamos.").
- The scene format is also the target for imported Word drawings if a converter is ever written (gap analysis).

## Notes

### Implementation notes (Phase 2, renderer)
- `hm_diagrams::geometry` evaluates points in list order. A reference to a later point or object is reported as
  `unknown_reference` with the referring step's id. Because of that, cycles cannot occur and need no error code of their own.
- A step that cannot be built fails with `construction_failed { id, reason }`. The reasons are `parallel`,
  `no_intersection`, `degenerate`, `wrong_object` and `bad_parameter`. An unnamed object is identified as
  `object:<index>`; the Studio shows it as "4. alakzat".
- The scene uses y-up units and is scaled to the print width (80 mm by default). Lines and rays are clipped to the
  figure's frame plus a 12 % margin.
- Point names go into the widest angular gap between the incident strokes. Circle and object labels use the
  shared `LabelPlacer`.
- `geometry_frame()` exposes the scene-to-SVG transform (`GeometryFrame`) so the Studio can turn pointer positions
  into scene coordinates for dragging. Hit regions are `point:<id>` and `object:<index>` (`HitKind::Object`).
- Limits: 60 points and 120 objects. Ids must be unique across points and objects.
- `schematic: true` prints "Az ábra nem méretarányos." under the figure and adds the same sentence to the alt text.
- Presets live in `hm_diagrams::presets` (`GeometryPreset`, `geometry_preset`, `regular_polygon(3–12)`). `cargo test`
  writes them to `apps/desktop/src/lib/diagrams/geometryPresets.ts`, so the gallery works without the backend. The
  Rust functions remain the source of truth, and `verify.sh` fails when the file is stale.
- `to_geometry` (IPC `diagram_to_geometry`) converts a triangle (all templates, with altitude, median, bisector,
  circumcircle, incircle and blanks) or a plane quadrilateral. Solids are refused with `invalid_data`. Converted ids
  keep the triangle kind's blank ids (`side_a`, `angle_b`); vertex blanks map to the point ids.
- Label placement: each label tries several anchors (along a segment: the middle, then a third of the way from
  either end). Ticks, parallel marks, right-angle marks and stroke crossings reserve their space.
- Studio form (`GeometryForm.svelte`, helpers in `diagrams/geometry.ts`):
  - Order: ready-made scenes, then the ten main tools as text chips (more tools in "További eszközök"), then the
    point and object lists, blanks and display options.
  - A point or object that others build on cannot be deleted; the message names its dependants. Renaming a point
    updates every reference to it.
  - Free points drag in the preview with half-unit snapping, using the frame of the drawing being shown.
    Dependent points can be selected but not moved.
  - The failing step's row is highlighted, and the message names it ("E pont: az alakzatok nem metszik egymást.").
- Vector labels are plain names; the renderer adds the arrows (`a + b` → a⃗ + b⃗), so the teacher never types markup.
- Review fixes (Phase 2 milestone):
  - `unknown_reference` names the step that refers to the missing id (a point id, or `object:<i>`). Ids must be
    unique across points and objects together.
  - Objects have a `hidden` flag that is separate from the line style, so hiding and showing an object keeps it
    dashed or thin. The legacy `hidden` style still works.
  - Right-angle marks print their label or blank. `angle_mark` with `arcs: 0` prints only the label.
  - Converted and preset scenes stay true when points are dragged:
    - circumcentre: perpendicular bisectors;
    - incentre and angle-bisector feet: bisector lines built from unit points on the arms;
    - parallelograms, the rhombus, squares and vector sums: `translate` and `rotate`;
    - the isosceles trapezoid: a mirrored foot.

    Helper points print no name.
  - Studio:
    - An arrow key moves a snapped point one grid step.
    - Blanks whose label is cleared are dropped.
    - Indices show as mₐ in the lists.
    - Dependent points look fixed in the preview.
    - Converting over an edited scene asks first.
  - Not done (deliberately): the object list is not folded, because it starts short. Label hit regions exist only
    for text objects; other labels are selected through their object.
