/**
 * Form ↔ spec mapping helpers for the five Diagram Studio builders (pure, unit-tested).
 * Defaults mirror `hm_diagrams::default_spec` so the studio looks the same with or without the backend.
 */
import type { DiagramSpec } from "../bindings/DiagramSpec";
import type { Endpoint } from "../bindings/Endpoint";
import type { IntervalSpec } from "../bindings/IntervalSpec";
import type { VennLayout } from "../bindings/VennLayout";
import type { ShapeKind } from "../bindings/ShapeKind";
import type { ShapeSpec } from "../bindings/ShapeSpec";
import type { TriangleTemplate } from "../bindings/TriangleTemplate";
import { formatHu } from "./num";

export type DiagramKind = DiagramSpec["kind"];
export type SpecOf<K extends DiagramKind> = Extract<DiagramSpec, { kind: K }>;

export const KINDS: DiagramKind[] = [
  "coordinate",
  "triangle",
  "shape",
  "venn",
  "number_line",
  "chart",
  "graph",
  "geometry",
];

// ---------------------------------------------------------------- defaults

export function defaultSpec(kind: DiagramKind): DiagramSpec {
  switch (kind) {
    case "coordinate":
      return {
        kind,
        x_min: -5,
        x_max: 5,
        y_min: -5,
        y_max: 5,
        grid: true,
        tick_labels: true,
        functions: [
          {
            name: "f",
            family: { type: "linear", m: 2, b: -3 },
            dashed: false,
            show_label: true,
          },
        ],
        points: [],
        auto_key_points: false,
      };
    case "triangle":
      return {
        kind,
        template: "right",
        sides: [6, 8, 10],
        vertex_labels: ["A", "B", "C"],
        side_labels: ["a", "b", "c"],
        angle_labels: ["α", "β", ""],
        angle_arcs: [true, true, false],
        right_angle_mark: true,
        altitude: null,
        median: null,
        bisector: null,
        circumcircle: false,
        incircle: false,
      };
    case "shape":
      return {
        kind,
        shape: "cuboid",
        a: 4,
        b: 3,
        c: 2.5,
        h: 3,
        r: 2,
        angle_deg: 60,
        labels: { a: "a", b: "b", c: "c" },
        vertex_labels: true,
        show_height: false,
        show_radius: false,
      };
    case "venn":
      return {
        kind,
        set_count: 2,
        set_labels: ["A", "B", "C"],
        universe: true,
        universe_label: "H",
        shaded: ["ab"],
        region_texts: {},
      };
    case "number_line":
      return {
        kind,
        min: -5,
        max: 5,
        step: 1,
        label_every: 1,
        intervals: [
          { from: { value: -2, closed: true }, to: null, label: "x ≥ −2" },
        ],
      };
    case "chart":
      return {
        kind,
        chart: "bar",
        categories: ["hétfő", "kedd", "szerda", "csütörtök", "péntek"],
        series: [{ name: "Eladott kifli", values: [12, 15, 9, 18, 14] }],
        points: [],
        raw: [],
        x_title: "",
        y_title: "darab",
        value_labels: true,
        pie_show: "percent",
        grid: true,
        blank: "none",
      };
    case "geometry":
      return defaultGeometry();
    case "graph":
      return {
        kind,
        vertices: ["A", "B", "C", "D", "E"].map((id) => ({ id, label: "" })),
        edges: (
          [
            ["A", "B"],
            ["B", "C"],
            ["C", "D"],
            ["D", "E"],
            ["E", "A"],
            ["A", "C"],
          ] as const
        ).map(([a, b]) => ({
          a,
          b,
          label: "",
          directed: false,
          style: "solid" as const,
        })),
        layout: "circle",
        vertex_style: "dot",
        show_degrees: false,
        blank: "none",
      };
  }
}

// ---------------------------------------------------------------- B. triangle

/** What the teacher types for each template (the meaning of `a`, `b`, `c` depends on it). */
export interface TriangleInputs {
  a: number;
  b: number;
  c: number;
}

/**
 * Template-specific inputs → `sides [a, b, c]`, exactly as the renderer interprets them:
 * right = legs a, b and computed hypotenuse; isosceles = leg a (= b) and base c; equilateral = a for all.
 */
export function sidesFromInputs(
  template: TriangleTemplate,
  i: TriangleInputs,
): [number, number, number] {
  switch (template) {
    case "right":
      return [i.a, i.b, Math.hypot(i.a, i.b)];
    case "isosceles":
      return [i.a, i.a, i.c];
    case "equilateral":
      return [i.a, i.a, i.a];
    case "general":
      return [i.a, i.b, i.c];
  }
}

export function inputsFromSides(
  _template: TriangleTemplate,
  sides: readonly [number, number, number],
): TriangleInputs {
  return { a: sides[0], b: sides[1], c: sides[2] };
}

/** Strict triangle inequality on the effective sides (mirrors `DiagramError::InvalidTriangle`). */
export function triangleProblem(
  sides: readonly [number, number, number],
): "non_positive" | "inequality" | null {
  const [a, b, c] = sides;
  if (!(a > 0 && b > 0 && c > 0)) return "non_positive";
  if (!(a + b > c && a + c > b && b + c > a)) return "inequality";
  return null;
}

/** Re-shapes sides when the template changes so the drawing stays valid and recognisable. */
export function switchTemplate(
  sides: readonly [number, number, number],
  to: TriangleTemplate,
): [number, number, number] {
  const [a, b, c] = sides;
  switch (to) {
    case "right":
      return sidesFromInputs(to, { a, b, c });
    case "isosceles": {
      const base = Math.min(c, 2 * a * 0.95);
      return [a, a, base > 0 ? base : a];
    }
    case "equilateral":
      return [a, a, a];
    case "general":
      return triangleProblem([a, b, c]) ? [5, 6, 7] : [a, b, c];
  }
}

// ---------------------------------------------------------------- C. shapes

export type DimKey = "a" | "b" | "c" | "h" | "r" | "angle_deg";
export type LabelKey = "a" | "b" | "c" | "m" | "r" | "s" | "d";
export type DimLabel =
  | "a"
  | "b"
  | "longBase"
  | "shortBase"
  | "height"
  | "angle"
  | "d1"
  | "d2"
  | "edge"
  | "cuboidA"
  | "cuboidB"
  | "cuboidC"
  | "radius"
  | "baseEdge";

export interface ShapeInfo {
  solid: boolean;
  dims: { key: DimKey; label: DimLabel }[];
  labels: LabelKey[];
  height: boolean;
  radius: boolean;
}

export const PLANE_SHAPES: ShapeKind[] = [
  "parallelogram",
  "trapezoid",
  "rhombus",
  "kite",
  "rectangle",
];
export const SOLID_SHAPES: ShapeKind[] = [
  "cube",
  "cuboid",
  "cylinder",
  "pyramid",
  "cone",
  "sphere",
];

/** Which dimension and label fields each shape uses (see the `ShapeSpec` doc comment). */
export const SHAPES: Record<ShapeKind, ShapeInfo> = {
  rectangle: {
    solid: false,
    dims: [
      { key: "a", label: "a" },
      { key: "b", label: "b" },
    ],
    labels: ["a", "b", "d"],
    height: false,
    radius: false,
  },
  parallelogram: {
    solid: false,
    dims: [
      { key: "a", label: "a" },
      { key: "b", label: "b" },
      { key: "angle_deg", label: "angle" },
    ],
    labels: ["a", "b", "m", "d"],
    height: true,
    radius: false,
  },
  trapezoid: {
    solid: false,
    dims: [
      { key: "a", label: "longBase" },
      { key: "c", label: "shortBase" },
      { key: "h", label: "height" },
    ],
    labels: ["a", "b", "c", "m", "d"],
    height: true,
    radius: false,
  },
  rhombus: {
    solid: false,
    dims: [
      { key: "a", label: "a" },
      { key: "angle_deg", label: "angle" },
    ],
    labels: ["a", "m", "d"],
    height: true,
    radius: false,
  },
  kite: {
    solid: false,
    dims: [
      { key: "a", label: "d1" },
      { key: "b", label: "d2" },
    ],
    labels: ["a", "b", "d"],
    height: false,
    radius: false,
  },
  cube: {
    solid: true,
    dims: [{ key: "a", label: "edge" }],
    labels: ["a", "d"],
    height: false,
    radius: false,
  },
  cuboid: {
    solid: true,
    dims: [
      { key: "a", label: "cuboidA" },
      { key: "b", label: "cuboidB" },
      { key: "c", label: "cuboidC" },
    ],
    labels: ["a", "b", "c", "d"],
    height: false,
    radius: false,
  },
  cylinder: {
    solid: true,
    dims: [
      { key: "r", label: "radius" },
      { key: "h", label: "height" },
    ],
    labels: ["r", "m"],
    height: true,
    radius: true,
  },
  pyramid: {
    solid: true,
    dims: [
      { key: "a", label: "baseEdge" },
      { key: "h", label: "height" },
    ],
    labels: ["a", "m", "s"],
    height: true,
    radius: false,
  },
  cone: {
    solid: true,
    dims: [
      { key: "r", label: "radius" },
      { key: "h", label: "height" },
    ],
    labels: ["r", "m", "s"],
    height: true,
    radius: true,
  },
  sphere: {
    solid: true,
    dims: [{ key: "r", label: "radius" }],
    labels: ["r"],
    height: false,
    radius: true,
  },
};

/** Switching shape: give the relevant labels a sensible default text if the teacher has not set one yet. */
export function switchShape(spec: ShapeSpec, to: ShapeKind): ShapeSpec {
  const labels = { ...spec.labels };
  for (const k of SHAPES[to].labels) {
    if (labels[k] === undefined && k !== "d" && k !== "s") labels[k] = k;
  }
  return { ...spec, shape: to, labels };
}

// ---------------------------------------------------------------- D. Venn

export type Membership = [boolean, boolean, boolean];

/** Elementary region ids in a stable order: 2 sets → a, b, ab; 3 sets → a, b, c, ab, ac, bc, abc; + `out` with H. */
export function regionIds(
  setCount: number,
  universe: boolean,
  layout: VennLayout = "standard",
): string[] {
  const three = setCount === 3;
  const ids =
    layout === "nested"
      ? three
        ? ["a", "ab", "abc"]
        : ["a", "ab"]
      : layout === "disjoint"
        ? three
          ? ["a", "b", "c"]
          : ["a", "b"]
        : three
          ? ["a", "b", "c", "ab", "ac", "bc", "abc"]
          : ["a", "b", "ab"];
  return universe ? [...ids, "out"] : ids;
}

export function membership(id: string): Membership {
  return [id.includes("a") && id !== "out", id.includes("b"), id.includes("c")];
}

export interface VennPreset {
  id: string;
  sets: 2 | 3;
  /** Needs the `out` region (complements) — enables the universe frame. */
  needsUniverse: boolean;
  test: (m: Membership) => boolean;
}

export const VENN_PRESETS: VennPreset[] = [
  { id: "intersect2", sets: 2, needsUniverse: false, test: ([a, b]) => a && b },
  { id: "union2", sets: 2, needsUniverse: false, test: ([a, b]) => a || b },
  { id: "aMinusB", sets: 2, needsUniverse: false, test: ([a, b]) => a && !b },
  { id: "bMinusA", sets: 2, needsUniverse: false, test: ([a, b]) => b && !a },
  { id: "symDiff", sets: 2, needsUniverse: false, test: ([a, b]) => a !== b },
  {
    id: "complement2",
    sets: 2,
    needsUniverse: true,
    test: ([a, b]) => !a && !b,
  },
  {
    id: "intersect3",
    sets: 3,
    needsUniverse: false,
    test: ([a, b, c]) => a && b && c,
  },
  {
    id: "union3",
    sets: 3,
    needsUniverse: false,
    test: ([a, b, c]) => a || b || c,
  },
  { id: "ab3", sets: 3, needsUniverse: false, test: ([a, b]) => a && b },
  { id: "ac3", sets: 3, needsUniverse: false, test: ([a, , c]) => a && c },
  { id: "bc3", sets: 3, needsUniverse: false, test: ([, b, c]) => b && c },
  {
    id: "abNotC",
    sets: 3,
    needsUniverse: false,
    test: ([a, b, c]) => a && b && !c,
  },
  {
    id: "onlyA3",
    sets: 3,
    needsUniverse: false,
    test: ([a, b, c]) => a && !b && !c,
  },
  {
    id: "complement3",
    sets: 3,
    needsUniverse: true,
    test: ([a, b, c]) => !a && !b && !c,
  },
];

/** Region ids shaded by a preset (in `regionIds` order). */
export function presetRegions(preset: VennPreset, setCount: number): string[] {
  return regionIds(setCount, true).filter((id) => preset.test(membership(id)));
}

/** Toggles one region id in the shaded list, keeping the canonical order. */
export function toggleRegion(
  shaded: readonly string[],
  id: string,
  setCount: number,
  layout: VennLayout = "standard",
): string[] {
  const set = new Set(shaded);
  if (set.has(id)) set.delete(id);
  else set.add(id);
  return regionIds(setCount, true, layout).filter((r) => set.has(r));
}

/** Drops shaded/text entries that do not exist in the current layout (after 3 → 2 sets or hiding H). */
export function pruneRegions(
  shaded: readonly string[],
  setCount: number,
  universe: boolean,
  layout: VennLayout = "standard",
): string[] {
  const valid = new Set(regionIds(setCount, universe, layout));
  return shaded.filter((id) => valid.has(id));
}

// ---------------------------------------------------------------- E. number line

const MINUS = "−";

/** Caption in Hungarian notation from the endpoints: `−2 ≤ x < 5`, `x ≥ −2`, `x < 5`, `x ∈ ℝ`. */
export function suggestCaption(
  iv: Pick<IntervalSpec, "from" | "to">,
  variable = "x",
): string {
  const f = (v: number) => formatHu(v).replace("-", MINUS);
  const { from, to } = iv;
  if (from && to)
    return `${f(from.value)} ${from.closed ? "≤" : "<"} ${variable} ${to.closed ? "≤" : "<"} ${f(to.value)}`;
  if (from) return `${variable} ${from.closed ? "≥" : ">"} ${f(from.value)}`;
  if (to) return `${variable} ${to.closed ? "≤" : "<"} ${f(to.value)}`;
  return `${variable} ∈ ℝ`;
}

/** Makes one side bounded/unbounded, restoring a sensible endpoint near the other one. */
export function setBounded(
  iv: IntervalSpec,
  side: "from" | "to",
  bounded: boolean,
  memory: Endpoint | null,
): IntervalSpec {
  if (!bounded) return { ...iv, [side]: null };
  if (iv[side]) return iv;
  const other = side === "from" ? iv.to : iv.from;
  const fallback: Endpoint = memory ?? {
    value: other ? other.value + (side === "from" ? -3 : 3) : 0,
    closed: true,
  };
  return { ...iv, [side]: { ...fallback } };
}

/** A second interval that does not overlap the first one visually. */
export function nextInterval(
  existing: readonly IntervalSpec[],
  min: number,
  max: number,
): IntervalSpec {
  const first = existing[0];
  const start = first?.to
    ? Math.min(first.to.value + 1, max - 1)
    : Math.round((min + max) / 2);
  const iv: IntervalSpec = {
    from: { value: start, closed: false },
    to: null,
    label: "",
  };
  return { ...iv, label: suggestCaption(iv) };
}

/** Mirrors `hm_diagrams::default_spec("geometry")`: trapezoid ABCD with the altitude DT and the diagonal AC. */
function defaultGeometry(): SpecOf<"geometry"> {
  const free = (id: string, x: number, y: number) => ({
    id,
    def: { type: "free" as const, x, y },
    dot: false,
  });
  return {
    kind: "geometry",
    points: [
      free("A", 0, 0),
      free("B", 8, 0),
      free("C", 6, 3.5),
      free("D", 2, 3.5),
      { id: "T", def: { type: "foot", p: "D", line: "ab" }, dot: false },
    ],
    objects: [
      {
        id: "ab",
        shape: { type: "segment", a: "A", b: "B" },
        style: "hidden",
        label: "",
      },
      {
        id: "",
        shape: { type: "polygon", points: ["A", "B", "C", "D"] },
        style: "main",
        label: "",
      },
      {
        id: "",
        shape: { type: "segment", a: "D", b: "T" },
        style: "dashed",
        label: "m",
      },
      {
        id: "",
        shape: { type: "right_angle", vertex: "T", from: "D", to: "B" },
        style: "main",
        label: "",
      },
      {
        id: "",
        shape: { type: "segment", a: "A", b: "C" },
        style: "thin",
        label: "",
      },
    ],
    schematic: true,
  };
}
