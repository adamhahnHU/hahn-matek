/**
 * Pure helpers of the coordinate-system form (ADR-021 "Coordinate extensions"): line styles, domain ends,
 * function names, object defaults and the Hungarian diagnosis of a renderer refusal.
 */
import type { CoordinateSpec } from "../bindings/CoordinateSpec";
import type { Domain } from "../bindings/Domain";
import type { Endpoint } from "../bindings/Endpoint";
import type { FunctionFamily } from "../bindings/FunctionFamily";
import type { FunctionPlot } from "../bindings/FunctionPlot";
import type { LineStyle } from "../bindings/LineStyle";
import { hu } from "../i18n/hu";

export const MAX_FUNCTIONS = 6;
export const MAX_PIECES = 6;
export const MAX_THROUGH = 30;
export const MAX_OBJECTS = 12;
export const MAX_POLYGON = 20;
export const MAX_STEP_TICKS = 200;

export const LINE_STYLES: LineStyle[] = [
  "solid",
  "dashed",
  "dotted",
  "dash_dot",
];

/** The pattern a function is drawn with (`line` overrides the older `dashed` flag). */
export function lineStyleOf(fn: FunctionPlot): LineStyle {
  return fn.line ?? (fn.dashed ? "dashed" : "solid");
}

/** Sets the pattern; solid and dashed are stored the pre-extension way, so old readers draw them the same. */
export function setLineStyle(fn: FunctionPlot, style: LineStyle): void {
  if (style === "solid" || style === "dashed") {
    fn.dashed = style === "dashed";
    delete fn.line;
  } else {
    fn.dashed = false;
    fn.line = style;
  }
}

const NAMES = ["f", "g", "h", "k", "p", "q"];

export function nextFunctionName(fns: FunctionPlot[]): string {
  const used = new Set(fns.map((f) => f.name));
  return NAMES.find((n) => !used.has(n)) ?? "";
}

/** Each added function gets the next pattern, so up to six graphs stay apart in black and white. */
export function nextLineStyle(fns: FunctionPlot[]): LineStyle {
  const used = new Set(fns.map(lineStyleOf));
  return LINE_STYLES.find((s) => !used.has(s)) ?? "solid";
}

// ---------------------------------------------------------------- domain ends

export type EndKind = "closed" | "open" | "none";
export const END_KINDS: EndKind[] = ["closed", "open", "none"];

export function endKind(e: Endpoint | undefined): EndKind {
  if (!e) return "none";
  return e.closed ? "closed" : "open";
}

/** Changes one end of a domain; `fallback` is the value used when an unbounded end becomes bounded. */
export function setEndKind(
  d: Domain,
  which: "from" | "to",
  kind: EndKind,
  fallback: number,
): Domain {
  const next: Domain = { ...d };
  if (kind === "none") delete next[which];
  else
    next[which] = {
      value: d[which]?.value ?? fallback,
      closed: kind === "closed",
    };
  return next;
}

export function setEndValue(
  d: Domain,
  which: "from" | "to",
  value: number,
): Domain {
  const cur = d[which];
  return cur ? { ...d, [which]: { ...cur, value } } : d;
}

/** A sensible starting domain inside the plotted range: `[x_min / 2; x_max / 2]`, rounded. */
export function defaultDomain(spec: CoordinateSpec): Domain {
  const lo = Math.round(spec.x_min / 2);
  const hi = Math.round(spec.x_max / 2);
  return {
    from: { value: lo, closed: true },
    to: { value: hi > lo ? hi : lo + 1, closed: true },
  };
}

// ---------------------------------------------------------------- objects

export type ObjectKind =
  | "lines"
  | "segments"
  | "polygons"
  | "circles"
  | "vectors";
export const OBJECT_KINDS: ObjectKind[] = [
  "lines",
  "segments",
  "polygons",
  "circles",
  "vectors",
];

/** Adds an object of the kind with a pleasant default that fits a −5…5 grid. Assigns a new array (rather than
 * pushing onto `spec.x ??= []`, whose value is the raw array) so that a reactive `spec` sees the change. */
export function addObject(spec: CoordinateSpec, kind: ObjectKind): void {
  switch (kind) {
    case "lines":
      spec.lines = [
        ...(spec.lines ?? []),
        {
          a: 1,
          b: -1,
          c: 0,
          label: "e",
          style: "solid",
        },
      ];
      break;
    case "segments":
      spec.segments = [
        ...(spec.segments ?? []),
        {
          from: [-2, -1],
          to: [3, 2],
          label: "",
          style: "solid",
          endpoints: true,
        },
      ];
      break;
    case "polygons":
      spec.polygons = [
        ...(spec.polygons ?? []),
        {
          points: [
            [0, 0],
            [4, 0],
            [1, 3],
          ],
          hatch: false,
          vertex_labels: ["A", "B", "C"],
        },
      ];
      break;
    case "circles":
      spec.circles = [
        ...(spec.circles ?? []),
        {
          center: [0, 0],
          r: 3,
          label: "k",
          style: "solid",
          show_center: true,
        },
      ];
      break;
    case "vectors":
      spec.vectors = [...(spec.vectors ?? []), { to: [3, 2], label: "v" }];
      break;
  }
}

export function objectCount(spec: CoordinateSpec, kind: ObjectKind): number {
  return spec[kind]?.length ?? 0;
}

/** Next unused vertex name (A, B, C …) of a polygon. */
export function nextVertexLabel(labels: string[]): string {
  const used = new Set(labels);
  for (let i = 0; i < 26; i++) {
    const n = String.fromCharCode(65 + i);
    if (!used.has(n)) return n;
  }
  return "";
}

// ---------------------------------------------------------------- refusal diagnosis

export interface CoordProblem {
  message: string;
  fields: string[];
}

const finite = (...v: number[]) => v.every((x) => Number.isFinite(x));

function badBase(f: FunctionFamily): boolean {
  return (
    (f.type === "exp" || f.type === "log") &&
    !(f.base > 0 && Math.abs(f.base - 1) > 1e-12)
  );
}

function throughOrderBad(f: FunctionFamily): boolean {
  return (
    f.type === "through_points" &&
    f.points.some(
      (q, i) =>
        !finite(q[0], q[1]) ||
        (i > 0 && !(q[0] > (f.points[i - 1]?.[0] ?? -Infinity))),
    )
  );
}

function domainBad(d: Domain | undefined): boolean {
  if (!d) return false;
  const lo = d.from?.value ?? -Infinity;
  const hi = d.to?.value ?? Infinity;
  return (
    !(hi > lo) ||
    (d.from !== undefined && !finite(d.from.value)) ||
    (d.to !== undefined && !finite(d.to.value))
  );
}

function piecesOverlap(f: FunctionFamily): boolean {
  if (f.type !== "piecewise") return false;
  const sorted = [...f.pieces].sort(
    (a, b) =>
      (a.domain.from?.value ?? -Infinity) - (b.domain.from?.value ?? -Infinity),
  );
  return sorted.some((p, i) => {
    if (domainBad(p.domain)) return true;
    const next = sorted[i + 1];
    if (!next) return false;
    const hi = p.domain.to?.value ?? Infinity;
    const lo = next.domain.from?.value ?? -Infinity;
    return (
      hi > lo ||
      (hi === lo && !!p.domain.to?.closed && !!next.domain.from?.closed)
    );
  });
}

/** Explains a refusal of the coordinate renderer in Hungarian, naming the fields to highlight. */
export function coordinateProblem(
  spec: CoordinateSpec,
  reason: string,
): CoordProblem {
  const P = hu.diagrams.problems;
  const fnFields = (pred: (fn: FunctionPlot) => boolean) =>
    spec.functions.flatMap((fn, i) => (pred(fn) ? [`fn${i}`] : []));
  const withFns = (
    message: string,
    pred: (fn: FunctionPlot) => boolean,
  ): CoordProblem => ({
    message,
    fields: ["functions", ...fnFields(pred)],
  });
  const pieces = (fn: FunctionPlot) =>
    fn.family.type === "piecewise" ? fn.family.pieces : [];

  if (reason === "invalid_count") {
    if (spec.functions.length > MAX_FUNCTIONS)
      return { message: P.functionCount, fields: ["functions"] };
    const pieceBad = (fn: FunctionPlot) =>
      fn.family.type === "piecewise" &&
      (fn.family.pieces.length === 0 || fn.family.pieces.length > MAX_PIECES);
    if (spec.functions.some(pieceBad)) return withFns(P.pieceCount, pieceBad);
    const throughBad = (fn: FunctionPlot) =>
      fn.family.type === "through_points" &&
      (fn.family.points.length < 2 || fn.family.points.length > MAX_THROUGH);
    if (spec.functions.some(throughBad))
      return withFns(P.throughCount, throughBad);
    return { message: P.objectCount, fields: ["objects"] };
  }
  if (reason === "invalid_dimension") {
    const base = (fn: FunctionPlot) =>
      badBase(fn.family) || pieces(fn).some((p) => badBase(p.family));
    if (spec.functions.some(base))
      return withFns(hu.diagrams.coordinate.baseHint, base);
    const order = (fn: FunctionPlot) => throughOrderBad(fn.family);
    if (spec.functions.some(order)) return withFns(P.throughOrder, order);
    return { message: P.objectData, fields: ["objects"] };
  }
  // invalid_range
  const rangeFields = [
    ...(spec.x_min >= spec.x_max ? ["x"] : []),
    ...(spec.y_min >= spec.y_max ? ["y"] : []),
  ];
  if (rangeFields.length)
    return { message: P.coordinateRange, fields: rangeFields };
  const stepBad = (k: number | undefined, span: number) =>
    k !== undefined && (!(k > 0) || span / k > MAX_STEP_TICKS);
  if (
    stepBad(spec.x_step, spec.x_max - spec.x_min) ||
    stepBad(spec.y_step, spec.y_max - spec.y_min)
  )
    return { message: P.stepProblem, fields: ["steps"] };
  const dom = (fn: FunctionPlot) =>
    domainBad(fn.domain) || piecesOverlap(fn.family);
  if (spec.functions.some(dom)) return withFns(P.domainProblem, dom);
  return { message: P.coordinateRange, fields: ["x", "y"] };
}

/** Features the demo renderer does not draw (the real renderer does): the preview says so in demo mode. */
export function usesDemoUnsupported(spec: CoordinateSpec): boolean {
  return (
    !!spec.x_title ||
    !!spec.y_title ||
    spec.x_step !== undefined ||
    spec.y_step !== undefined ||
    OBJECT_KINDS.some((k) => objectCount(spec, k) > 0)
  );
}
