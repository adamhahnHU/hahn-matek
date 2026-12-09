/**
 * Pure spec transformations behind the chart and graph forms (kept out of the components so they can be tested
 * and so a re-skinned UI reuses them unchanged).
 */
import type { ChartType } from "../bindings/ChartType";
import type { Fill } from "../bindings/Fill";
import type { GraphEdge } from "../bindings/GraphEdge";
import { hu } from "../i18n/hu";
import type { SpecOf } from "./model";
import { fill, parseHu } from "./num";

export type ChartSpecT = SpecOf<"chart">;
export type GraphSpecT = SpecOf<"graph">;

export const CHART_TYPES: ChartType[] = [
  "bar",
  "grouped_bar",
  "histogram",
  "pie",
  "line",
  "scatter",
  "box_plot",
];
export const MAX_CATEGORIES = 30;
export const MAX_PIE = 12;
export const MAX_SERIES = 3;
export const MAX_POINTS = 60;
export const MAX_VERTICES = 20;
export const MAX_EDGES = 60;

/** Chart types drawn from `categories` + `series`. */
export function usesCategories(t: ChartType): boolean {
  return t !== "scatter" && t !== "box_plot";
}

/** Chart types that take more than one series. */
export function allowsSeries(t: ChartType): boolean {
  return t === "bar" || t === "grouped_bar" || t === "line";
}

/** Switches the chart type, keeping the teacher's data where it still fits and seeding what the new type needs. */
export function switchChartType(s: ChartSpecT, t: ChartType): ChartSpecT {
  const next: ChartSpecT = structuredClone(s);
  next.chart = t;
  const n = next.categories.length;
  if (usesCategories(t)) {
    if (n === 0) {
      next.categories = ["A", "B", "C"];
      next.series = [{ name: "", values: [3, 5, 2] }];
    }
    if (next.series.length === 0)
      next.series = [{ name: "", values: next.categories.map(() => 0) }];
    if (!allowsSeries(t)) next.series = next.series.slice(0, 1);
    if (t === "grouped_bar" && next.series.length < 2) {
      next.series.push({
        name: fill(hu.diagrams.chart.seriesNameN, { n: 2 }),
        values: next.categories.map(() => 0),
      });
    }
    if (t === "pie") {
      next.categories = next.categories.slice(0, MAX_PIE);
      next.series = next.series.map((x) => ({
        ...x,
        values: x.values.slice(0, MAX_PIE).map((v) => Math.abs(v)),
      }));
    }
  }
  if (t === "scatter" && next.points.length === 0) {
    next.points = [
      [1, 2],
      [2, 3],
      [3, 5],
      [4, 4],
    ];
  }
  if (t === "box_plot" && next.raw.length === 0 && !next.five_number) {
    next.raw = [2, 3, 3, 5, 6, 7, 7, 8, 9, 12];
  }
  if ((t === "pie") !== (s.chart === "pie")) delete next.fills;
  else if (next.fills) next.fills = next.fills.slice(0, fillCount(next));
  if (next.fills?.length === 0) delete next.fills;
  return next;
}

/** The default black-and-white fills, in the order the renderer hands them out (ADR-021 §4). */
export const FILLS: readonly Fill[] = [
  "diagonal",
  "cross",
  "horizontal",
  "dotted",
  "solid",
  "white",
];

/** How many fills the chart shows: one per sector for a pie, one per series for bars; none for the other types. */
export function fillCount(s: ChartSpecT): number {
  if (s.chart === "pie") return s.categories.length;
  if (s.chart === "bar" || s.chart === "grouped_bar" || s.chart === "histogram")
    return s.series.length;
  return 0;
}

/** The fill drawn for series (or sector) `i`: the teacher's choice, else the palette's. */
export function fillAt(s: ChartSpecT, i: number): Fill {
  return s.fills?.[i] ?? FILLS[i % FILLS.length]!;
}

/** Chooses the fill of series (or sector) `i`, spelling out the palette defaults before it. */
export function setFill(s: ChartSpecT, i: number, f: Fill): void {
  const fills = Array.from(
    { length: Math.max(i + 1, s.fills?.length ?? 0) },
    (_, k) => fillAt(s, k),
  );
  fills[i] = f;
  s.fills = fills;
}

/**
 * Drops the fill of series (or sector) `i` before it is removed, so the ones after it keep their look: once the
 * teacher chose any fill, the palette defaults are spelled out first. Call it before removing the row or series.
 */
export function removeFill(s: ChartSpecT, i: number): void {
  if (!s.fills) return;
  const fills = Array.from({ length: fillCount(s) }, (_, k) => fillAt(s, k));
  fills.splice(i, 1);
  s.fills = fills;
  if (s.fills.length === 0) delete s.fills;
}

/**
 * Minimum, alsó kvartilis, medián, felső kvartilis, maximum by the school (half-median) method of ADR-022 §1 —
 * the same rule as `hm_math_core::stats`: for an odd count the median belongs to neither half.
 */
export function fiveNumber(
  values: number[],
): [number, number, number, number, number] | null {
  const s = [...values].sort((a, b) => a - b);
  if (s.length === 0) return null;
  const median = (xs: number[]) => {
    const m = Math.floor(xs.length / 2);
    return xs.length % 2 ? xs[m]! : (xs[m - 1]! + xs[m]!) / 2;
  };
  const half = Math.floor(s.length / 2);
  const lower = s.length > 1 ? s.slice(0, half) : s;
  const upper = s.length > 1 ? s.slice(s.length - half) : s;
  return [s[0]!, median(lower), median(s), median(upper), s[s.length - 1]!];
}

/** A "nice" value axis from 0 (or the data minimum when negative) to just above the maximum. */
export function suggestScale(values: number[]): {
  min: number;
  max: number;
  step: number;
} {
  const finite = values.filter(Number.isFinite);
  const hi = Math.max(0, ...finite);
  const lo = Math.min(0, ...finite);
  const span = hi - lo || 1;
  const raw = span / 5;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step =
    ([1, 2, 5, 10].map((k) => k * mag).find((k) => k >= raw) ?? 10 * mag) || 1;
  return {
    min: Math.floor(lo / step) * step,
    max: Math.ceil(hi / step) * step || step,
    step,
  };
}

/** Parses raw box-plot data typed as `3; 5; 7,5 8` (semicolons, spaces or line breaks). `null` when unreadable. */
export function parseRaw(text: string): number[] | null {
  const parts = text
    .split(/[;\s]+/u)
    .map((p) => p.trim())
    .filter(Boolean);
  const out: number[] = [];
  for (const p of parts) {
    const v = parseHu(p);
    if (v === null) return null;
    out.push(v);
  }
  return out;
}

// ---------------------------------------------------------------- graphs

/** Parses a degree sequence typed as `3, 3, 2` or `3 3 2`; `null` unless 1–20 non-negative integers. */
export function parseDegrees(text: string): number[] | null {
  const parts = text
    .split(/[,;\s]+/u)
    .map((p) => p.trim())
    .filter(Boolean);
  if (parts.length === 0 || parts.length > MAX_VERTICES) return null;
  const out = parts.map((p) => (/^\d+$/u.test(p) ? Number(p) : NaN));
  return out.every((v) => Number.isInteger(v) && v >= 0) ? out : null;
}

function sameEdge(e: GraphEdge, a: string, b: string): boolean {
  return (e.a === a && e.b === b) || (!e.directed && e.a === b && e.b === a);
}

/** Click-two-vertices editing: removes an edge between `a` and `b` if there is one, otherwise adds it. */
export function toggleEdge(s: GraphSpecT, a: string, b: string): GraphSpecT {
  const next: GraphSpecT = structuredClone(s);
  const i = next.edges.findIndex((e) => sameEdge(e, a, b));
  if (i >= 0) next.edges.splice(i, 1);
  else if (next.edges.length < MAX_EDGES)
    next.edges.push({ a, b, label: "", directed: false, style: "solid" });
  return next;
}

/** Renames a vertex and every edge end that refers to it. */
export function renameVertex(
  s: GraphSpecT,
  index: number,
  id: string,
): GraphSpecT {
  const next: GraphSpecT = structuredClone(s);
  const v = next.vertices[index];
  if (!v) return next;
  const old = v.id;
  v.id = id;
  for (const e of next.edges) {
    if (e.a === old) e.a = id;
    if (e.b === old) e.b = id;
  }
  return next;
}

/** Centre of a vertex hit region (`M x,y m-r,0 a…`, as `graph.rs` draws it), in the drawing's units. */
export function pointCentre(path: string): [number, number] | null {
  const m = /^M\s*(-?[\d.]+)[,\s]+(-?[\d.]+)/u.exec(path);
  return m ? [Number(m[1]), Number(m[2])] : null;
}

const round1 = (x: number) => Math.round(x * 10) / 10;

/** Drawing units (px at 96 dpi) per millimetre of paper, as `graph.rs` lays out. */
const PX_MM = 96 / 25.4;

/**
 * Moves vertex `id` by (dx, dy) drawing units (y down, as on screen). The first move pins every vertex where it is
 * drawn now, in millimetres ("Megadott helyeken" layout with `positions_mm`), so the graph keeps its shape and
 * size; later moves shift the stored position, so quick repeated moves add up even before the preview catches up.
 */
export function moveVertex(
  s: GraphSpecT,
  points: { id: string; path: string }[],
  id: string,
  dx: number,
  dy: number,
): GraphSpecT {
  const next: GraphSpecT = structuredClone(s);
  const pinned =
    next.layout === "manual" &&
    next.positions_mm === true &&
    next.vertices.every((v) => !!v.pos);
  if (!pinned) {
    const drawn = new Map(
      points.map((p) => [p.id.replace(/^vertex:/u, ""), pointCentre(p.path)]),
    );
    if (next.vertices.some((v) => !drawn.get(v.id.trim()))) return next;
    for (const v of next.vertices) {
      const [x, y] = drawn.get(v.id.trim())!;
      v.pos = [round1(x / PX_MM), round1(-y / PX_MM)];
    }
    next.layout = "manual";
    next.positions_mm = true;
  }
  const v = next.vertices.find((u) => u.id.trim() === id);
  if (v?.pos)
    v.pos = [round1(v.pos[0] + dx / PX_MM), round1(v.pos[1] - dy / PX_MM)];
  return next;
}

/** Adds a vertex; in the "Megadott helyeken" layout it goes to the right of the others, at their mean height. */
export function addVertex(s: GraphSpecT): GraphSpecT {
  const next: GraphSpecT = structuredClone(s);
  const v: GraphSpecT["vertices"][number] = {
    id: nextVertexName(next),
    label: "",
  };
  const placed = next.vertices
    .map((u) => u.pos)
    .filter((p): p is [number, number] => !!p);
  if (
    next.layout === "manual" &&
    placed.length > 0 &&
    placed.length === next.vertices.length
  ) {
    const xs = placed.map((p) => p[0]);
    const span = Math.max(...xs) - Math.min(...xs);
    const gap =
      placed.length > 1 && span > 0
        ? span / (placed.length - 1)
        : next.positions_mm
          ? 15
          : 1;
    v.pos = [
      round1(Math.max(...xs) + gap),
      round1(placed.reduce((a, p) => a + p[1], 0) / placed.length),
    ];
  }
  next.vertices.push(v);
  return next;
}

/** The first free single-letter (then numbered) vertex name. */
export function nextVertexName(s: GraphSpecT): string {
  const used = new Set(s.vertices.map((v) => v.id.trim()));
  for (const c of "ABCDEFGHIJKLMNOPQRSTUVWXYZ") if (!used.has(c)) return c;
  let n = s.vertices.length + 1;
  while (used.has(`v${n}`)) n++;
  return `v${n}`;
}

/** Removes the last vertex and its edges. */
export function removeLastVertex(s: GraphSpecT): GraphSpecT {
  const next: GraphSpecT = structuredClone(s);
  const v = next.vertices.pop();
  if (v) next.edges = next.edges.filter((e) => e.a !== v.id && e.b !== v.id);
  return next;
}

/** Vertex display name (label, or id when the label is empty). */
export function vertexName(s: GraphSpecT, id: string): string {
  const v = s.vertices.find((x) => x.id === id);
  return v?.label.trim() || id;
}
