/**
 * Geometry scene editing (ADR-023 §4): Hungarian names for points and objects, reference bookkeeping (what may be
 * deleted), the construction tools of the Studio form and free-point dragging. Pure functions over the spec; the
 * backend evaluates and draws.
 */
import type { GeoObject } from "../bindings/GeoObject";
import type { GeoPoint } from "../bindings/GeoPoint";
import type { GeoShape } from "../bindings/GeoShape";
import type { GeometryFrame } from "../bindings/GeometryFrame";
import type { PointDef } from "../bindings/PointDef";
import { hu } from "../i18n/hu";
import type { SpecOf } from "./model";
import { fill, formatHu } from "./num";

export type Geo = SpecOf<"geometry">;
const G = hu.diagrams.geometry;

export const MAX_POINTS = 60;
export const MAX_OBJECTS = 120;

// ---------------------------------------------------------------- references

/** Ids a point definition refers to (points or objects). */
export function pointRefs(def: PointDef): string[] {
  switch (def.type) {
    case "free":
      return [];
    case "midpoint":
    case "on_segment":
    case "intersection":
      return [def.a, def.b];
    case "on_circle":
      return [def.circle];
    case "foot":
      return [def.p, def.line];
    case "rotate":
      return [def.p, def.center];
    case "translate":
      return [def.p, def.by];
    case "regular_polygon_vertex":
      return [def.center];
  }
}

/** Point ids an object is drawn from. */
export function shapeRefs(shape: GeoShape): string[] {
  switch (shape.type) {
    case "segment":
    case "ray":
    case "line":
    case "equal_ticks":
    case "parallel_marks":
    case "dimension":
      return [shape.a, shape.b];
    case "polygon":
    case "hatch":
      return [...shape.points];
    case "circle":
      return shape.through ? [shape.center, shape.through] : [shape.center];
    case "arc":
    case "sector":
      return [shape.center, shape.from, shape.to];
    case "vector":
      return [shape.from, shape.to];
    case "angle_mark":
    case "right_angle":
      return [shape.vertex, shape.from, shape.to];
    case "text":
      return [];
  }
}

/** Every id in use (points and named objects share one name space). */
export function usedIds(g: Geo): Set<string> {
  const ids = new Set(g.points.map((p) => p.id));
  for (const o of g.objects) if (o.id.trim()) ids.add(o.id.trim());
  return ids;
}

/** Hungarian names of the steps that build on `id` (empty: it can be deleted). */
export function usersOf(g: Geo, id: string): string[] {
  const out: string[] = [];
  for (const p of g.points)
    if (p.id !== id && pointRefs(p.def).includes(id)) out.push(pointTitle(p));
  g.objects.forEach((o, i) => {
    if (o.id !== id && shapeRefs(o.shape).includes(id))
      out.push(objectName(g, i));
  });
  return out;
}

// ---------------------------------------------------------------- names

/** The printed name of a point, or its id when it prints none. */
export function pointName(p: GeoPoint): string {
  const label = p.label?.trim();
  return label === undefined || label === "" ? p.id : label;
}

/** "A pont", for lists and error messages. */
export function pointTitle(p: GeoPoint): string {
  return fill(G.pointTitle, { name: pointName(p) });
}

function nameOf(g: Geo, id: string): string {
  const p = g.points.find((q) => q.id === id);
  if (p) return pointName(p);
  const i = g.objects.findIndex((q) => q.id === id);
  return i >= 0 ? objectName(g, i) : id;
}

/** Joins point names: single letters run together (`ABCD`), longer names get commas. */
export function joinNames(g: Geo, ids: string[]): string {
  const names = ids.map((id) => nameOf(g, id));
  return names.every((n) => [...n].length === 1)
    ? names.join("")
    : names.join(", ");
}

/** How a point is built, in Hungarian ("AB felezőpontja"). */
export function describePoint(g: Geo, p: GeoPoint): string {
  const d = p.def;
  const D = G.describe;
  const n = (id: string) => nameOf(g, id);
  switch (d.type) {
    case "free":
      return fill(D.free, { x: formatHu(d.x), y: formatHu(d.y) });
    case "midpoint":
      return fill(D.midpoint, { ab: joinNames(g, [d.a, d.b]) });
    case "on_segment":
      return fill(D.on_segment, { ab: joinNames(g, [d.a, d.b]) });
    case "on_circle":
      return fill(D.on_circle, { c: n(d.circle) });
    case "intersection":
      return fill(D.intersection, { a: n(d.a), b: n(d.b) });
    case "foot":
      return fill(D.foot, { p: n(d.p), line: n(d.line) });
    case "rotate":
      return fill(D.rotate, {
        p: n(d.p),
        c: n(d.center),
        deg: formatHu(d.degrees),
      });
    case "translate":
      return fill(D.translate, { p: n(d.p), by: n(d.by) });
    case "regular_polygon_vertex":
      return fill(D.regular, { n: d.n, k: d.k + 1 });
  }
}

/** The Hungarian name of object `i` ("AB szakasz", "k kör", "BAD szög jelölése"). */
export function objectName(g: Geo, i: number): string {
  const o = g.objects[i];
  if (!o) return "";
  const s = o.shape;
  const O = G.objectNames;
  const label = plainLabel(o.label.trim());
  const ab = (a: string, b: string) => joinNames(g, [a, b]);
  switch (s.type) {
    case "segment":
      return fill(O.segment, { ab: ab(s.a, s.b) });
    case "ray":
      return fill(O.ray, { ab: ab(s.a, s.b) });
    case "line":
      return label
        ? fill(O.lineNamed, { name: label })
        : fill(O.line, { ab: ab(s.a, s.b) });
    case "polygon":
      return fill(O.polygon, { pts: joinNames(g, s.points) });
    case "circle":
      return label && [...label].length <= 3
        ? fill(O.circleNamed, { name: label })
        : fill(O.circle, { c: nameOf(g, s.center) });
    case "arc":
      return fill(O.arc, { c: nameOf(g, s.center) });
    case "sector":
      return fill(O.sector, { c: nameOf(g, s.center) });
    case "vector":
      return fill(O.vector, { ab: ab(s.from, s.to) });
    case "angle_mark":
      return fill(O.angle, { abc: joinNames(g, [s.from, s.vertex, s.to]) });
    case "right_angle":
      return fill(O.right_angle, { v: nameOf(g, s.vertex) });
    case "equal_ticks":
      return fill(O.equal_ticks, { ab: ab(s.a, s.b) });
    case "parallel_marks":
      return fill(O.parallel_marks, { ab: ab(s.a, s.b) });
    case "dimension":
      return fill(O.dimension, { ab: ab(s.a, s.b) });
    case "text":
      return fill(O.text, { t: label });
    case "hatch":
      return fill(O.hatch, { pts: joinNames(g, s.points) });
  }
}

/** The name the error message uses for a step id (`object:3` → "4. alakzat: …"). */
export function stepIndex(
  g: Geo,
  id: string,
): { point: number } | { object: number } | null {
  const m = /^object:(\d+)$/u.exec(id);
  if (m) return { object: Number(m[1]) };
  const p = g.points.findIndex((q) => q.id === id);
  if (p >= 0) return { point: p };
  const o = g.objects.findIndex((q) => q.id === id);
  return o >= 0 ? { object: o } : null;
}

// ---------------------------------------------------------------- new ids

const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/** The first capital letter not in use, then P1, P2, … */
export function nextPointId(g: Geo): string {
  const used = usedIds(g);
  for (const l of LETTERS) if (!used.has(l)) return l;
  for (let k = 1; ; k++) if (!used.has(`P${k}`)) return `P${k}`;
}

/** A fresh object id from its points (`ab`, `ab2`, …) for objects other steps refer to. */
export function freshObjectId(g: Geo, base: string): string {
  const used = usedIds(g);
  const root =
    base
      .toLowerCase()
      .replace(/[^\p{L}\d]/gu, "")
      .slice(0, 8) || "o";
  if (!used.has(root)) return root;
  for (let k = 2; ; k++) if (!used.has(`${root}${k}`)) return `${root}${k}`;
}

/** Gives object `i` an id (so a point can refer to it) and returns it. */
export function ensureObjectId(g: Geo, i: number): string {
  const o = g.objects[i];
  if (!o) return "";
  if (o.id.trim()) return o.id.trim();
  o.id = freshObjectId(g, shapeRefs(o.shape).join("") || o.shape.type);
  return o.id;
}

/** Point ids typed as `ABCD` or `A, B, C` (names or ids); `null` names an unknown point. */
export function parsePointList(
  g: Geo,
  text: string,
): { ids: string[] } | { unknown: string } {
  const byName = new Map<string, string>();
  for (const p of g.points) {
    byName.set(p.id, p.id);
    byName.set(pointName(p), p.id);
  }
  const trimmed = text.trim();
  const parts = /[,;\s]/u.test(trimmed)
    ? trimmed.split(/[,;\s]+/u).filter(Boolean)
    : [...trimmed];
  const ids: string[] = [];
  for (const part of parts) {
    const id = byName.get(part);
    if (!id) return { unknown: part };
    ids.push(id);
  }
  return { ids };
}

// ---------------------------------------------------------------- objects by kind

export interface Choice {
  value: string;
  label: string;
}

export function pointChoices(g: Geo): Choice[] {
  return g.points.map((p) => ({ value: p.id, label: pointName(p) }));
}

/** Objects a point can be constructed on: `line` = segments, rays, lines; `circle` = circles. */
export function objectChoices(
  g: Geo,
  kind: "line" | "circle" | "curve",
): Choice[] {
  const ok = (s: GeoShape) =>
    kind === "line"
      ? s.type === "segment" || s.type === "ray" || s.type === "line"
      : kind === "circle"
        ? s.type === "circle"
        : ["segment", "ray", "line", "circle"].includes(s.type);
  const out: Choice[] = [];
  g.objects.forEach((o, i) => {
    if (ok(o.shape)) out.push({ value: `#${i}`, label: objectName(g, i) });
  });
  return out;
}

/** Resolves an object choice (`#3`) to an id, naming the object if needed. */
function objectRef(g: Geo, value: string): string {
  const m = /^#(\d+)$/u.exec(value);
  return m ? ensureObjectId(g, Number(m[1])) : value;
}

// ---------------------------------------------------------------- tools

export type FieldKind =
  | "point"
  | "line"
  | "circle"
  | "curve"
  | "points"
  | "number"
  | "text"
  | "which"
  | "dimension";

export interface ToolField {
  key: string;
  kind: FieldKind;
  /** Default for number fields. */
  value?: number;
  min?: number;
  max?: number;
  integer?: boolean;
}

export type ToolId = keyof typeof hu.diagrams.geometry.tools;

export interface Tool {
  id: ToolId;
  fields: ToolField[];
  /** Creates a point (with a new name) rather than an object. */
  makesPoint: boolean;
  /** Shown in the first row (ADR-023 §4: the ten most used tools). */
  main: boolean;
}

const pt = (key: string): ToolField => ({ key, kind: "point" });
const num = (
  key: string,
  value: number,
  extra: Partial<ToolField> = {},
): ToolField => ({ key, kind: "number", value, ...extra });
const text: ToolField = { key: "label", kind: "text" };

export const TOOLS: Tool[] = [
  {
    id: "point",
    fields: [num("x", 0), num("y", 0)],
    makesPoint: true,
    main: true,
  },
  {
    id: "segment",
    fields: [pt("a"), pt("b"), text],
    makesPoint: false,
    main: true,
  },
  {
    id: "line",
    fields: [pt("a"), pt("b"), text],
    makesPoint: false,
    main: true,
  },
  {
    id: "polygon",
    fields: [{ key: "points", kind: "points" }],
    makesPoint: false,
    main: true,
  },
  {
    id: "circle",
    fields: [pt("center"), num("r", 2, { min: 0 }), text],
    makesPoint: false,
    main: true,
  },
  {
    id: "angle",
    fields: [
      pt("from"),
      pt("vertex"),
      pt("to"),
      num("arcs", 1, { min: 1, max: 3, integer: true }),
      text,
    ],
    makesPoint: false,
    main: true,
  },
  {
    id: "right_angle",
    fields: [pt("from"), pt("vertex"), pt("to")],
    makesPoint: false,
    main: true,
  },
  { id: "midpoint", fields: [pt("a"), pt("b")], makesPoint: true, main: true },
  {
    id: "foot",
    fields: [pt("p"), { key: "line", kind: "line" }],
    makesPoint: true,
    main: true,
  },
  {
    id: "dimension",
    fields: [pt("a"), pt("b"), { key: "kind", kind: "dimension" }, text],
    makesPoint: false,
    main: true,
  },
  // Further tools ("További eszközök").
  {
    id: "ray",
    fields: [pt("a"), pt("b"), text],
    makesPoint: false,
    main: false,
  },
  {
    id: "vector",
    fields: [pt("a"), pt("b"), text],
    makesPoint: false,
    main: false,
  },
  {
    id: "circle_through",
    fields: [pt("center"), pt("through"), text],
    makesPoint: false,
    main: false,
  },
  {
    id: "intersection",
    fields: [
      { key: "objA", kind: "curve" },
      { key: "objB", kind: "curve" },
      { key: "which", kind: "which" },
    ],
    makesPoint: true,
    main: false,
  },
  {
    id: "on_segment",
    fields: [pt("a"), pt("b"), num("t", 0.5, { min: 0, max: 1 })],
    makesPoint: true,
    main: false,
  },
  {
    id: "on_circle",
    fields: [{ key: "circle", kind: "circle" }, num("angle", 90)],
    makesPoint: true,
    main: false,
  },
  {
    id: "rotate",
    fields: [pt("p"), pt("center"), num("degrees", 90)],
    makesPoint: true,
    main: false,
  },
  {
    id: "arc",
    fields: [pt("center"), pt("from"), pt("to"), text],
    makesPoint: false,
    main: false,
  },
  {
    id: "sector",
    fields: [pt("center"), pt("from"), pt("to"), text],
    makesPoint: false,
    main: false,
  },
  {
    id: "equal_ticks",
    fields: [
      pt("a"),
      pt("b"),
      num("count", 1, { min: 1, max: 3, integer: true }),
    ],
    makesPoint: false,
    main: false,
  },
  {
    id: "parallel_marks",
    fields: [
      pt("a"),
      pt("b"),
      num("count", 1, { min: 1, max: 3, integer: true }),
    ],
    makesPoint: false,
    main: false,
  },
  {
    id: "hatch",
    fields: [{ key: "points", kind: "points" }],
    makesPoint: false,
    main: false,
  },
  {
    id: "text",
    fields: [num("x", 0), num("y", 0), text],
    makesPoint: false,
    main: false,
  },
];

export type ToolValues = Record<string, string | number>;

/** Starting values for a tool: the first points in order, the field defaults. */
export function toolDefaults(g: Geo, tool: Tool): ToolValues {
  const v: ToolValues = {};
  let k = 0;
  const ids = g.points.map((p) => p.id);
  for (const f of tool.fields) {
    switch (f.kind) {
      case "point":
        v[f.key] = ids[Math.min(k++, Math.max(0, ids.length - 1))] ?? "";
        break;
      case "number":
        v[f.key] = f.value ?? 0;
        break;
      case "line":
      case "circle":
      case "curve":
        v[f.key] =
          objectChoices(g, f.kind)[f.key === "objB" ? 1 : 0]?.value ?? "";
        break;
      case "which":
        v[f.key] = 0;
        break;
      case "dimension":
        v[f.key] = "arrow";
        break;
      default:
        v[f.key] = "";
    }
  }
  return v;
}

export type ToolError =
  | { code: "same_points" }
  | { code: "missing" }
  | { code: "unknown_point"; name: string }
  | { code: "too_few_points" }
  | { code: "too_many" }
  | { code: "bad_radius" };

/** Adds the tool's point or object to the scene (mutates `g`); returns the problem when it cannot. */
export function applyTool(g: Geo, tool: Tool, v: ToolValues): ToolError | null {
  const str = (k: string) => String(v[k] ?? "").trim();
  const n = (k: string) => Number(v[k] ?? 0);
  const label = str("label");
  const pointFields = tool.fields
    .filter((f) => f.kind === "point")
    .map((f) => str(f.key));
  if (pointFields.some((id) => !id)) return { code: "missing" };
  if (
    pointFields.length >= 2 &&
    tool.id !== "angle" &&
    tool.id !== "right_angle" &&
    tool.id !== "arc" &&
    tool.id !== "sector" &&
    new Set(pointFields).size < pointFields.length
  )
    return { code: "same_points" };
  if (
    (tool.id === "angle" || tool.id === "right_angle") &&
    (str("vertex") === str("from") || str("vertex") === str("to"))
  )
    return { code: "same_points" };

  if (tool.makesPoint) {
    if (g.points.length >= MAX_POINTS) return { code: "too_many" };
    let def: PointDef;
    switch (tool.id) {
      case "point":
        def = { type: "free", x: n("x"), y: n("y") };
        break;
      case "midpoint":
        def = { type: "midpoint", a: str("a"), b: str("b") };
        break;
      case "foot":
        if (!str("line")) return { code: "missing" };
        def = { type: "foot", p: str("p"), line: objectRef(g, str("line")) };
        break;
      case "intersection":
        if (!str("objA") || !str("objB")) return { code: "missing" };
        if (str("objA") === str("objB")) return { code: "same_points" };
        def = {
          type: "intersection",
          a: objectRef(g, str("objA")),
          b: objectRef(g, str("objB")),
          which: n("which") === 1 ? 1 : 0,
        };
        break;
      case "on_segment":
        def = { type: "on_segment", a: str("a"), b: str("b"), t: n("t") };
        break;
      case "on_circle":
        if (!str("circle")) return { code: "missing" };
        def = {
          type: "on_circle",
          circle: objectRef(g, str("circle")),
          angle_deg: n("angle"),
        };
        break;
      case "rotate":
        def = {
          type: "rotate",
          p: str("p"),
          center: str("center"),
          degrees: n("degrees"),
        };
        break;
      default:
        return { code: "missing" };
    }
    g.points.push({
      id: nextPointId(g),
      def,
      dot: tool.id !== "foot" && tool.id !== "midpoint",
    });
    return null;
  }

  if (g.objects.length >= MAX_OBJECTS) return { code: "too_many" };
  let shape: GeoShape;
  switch (tool.id) {
    case "segment":
    case "ray":
    case "line":
      shape = { type: tool.id, a: str("a"), b: str("b") };
      break;
    case "vector":
      shape = { type: "vector", from: str("a"), to: str("b") };
      break;
    case "polygon":
    case "hatch": {
      const parsed = parsePointList(g, str("points"));
      if ("unknown" in parsed)
        return { code: "unknown_point", name: parsed.unknown };
      if (parsed.ids.length < 3) return { code: "too_few_points" };
      shape = { type: tool.id, points: parsed.ids };
      break;
    }
    case "circle":
      if (!(n("r") > 0)) return { code: "bad_radius" };
      shape = { type: "circle", center: str("center"), r: n("r") };
      break;
    case "circle_through":
      shape = {
        type: "circle",
        center: str("center"),
        through: str("through"),
      };
      break;
    case "angle":
      shape = {
        type: "angle_mark",
        vertex: str("vertex"),
        from: str("from"),
        to: str("to"),
        arcs: Math.min(3, Math.max(1, Math.round(n("arcs")))),
      };
      break;
    case "right_angle":
      shape = {
        type: "right_angle",
        vertex: str("vertex"),
        from: str("from"),
        to: str("to"),
      };
      break;
    case "arc":
    case "sector":
      shape = {
        type: tool.id,
        center: str("center"),
        from: str("from"),
        to: str("to"),
      };
      break;
    case "equal_ticks":
    case "parallel_marks":
      shape = {
        type: tool.id,
        a: str("a"),
        b: str("b"),
        count: Math.min(3, Math.max(1, Math.round(n("count")))),
      };
      break;
    case "dimension":
      shape = {
        type: "dimension",
        a: str("a"),
        b: str("b"),
        kind: str("kind") === "brace" ? "brace" : "arrow",
        flip: false,
      };
      break;
    case "text":
      if (!label) return { code: "missing" };
      shape = { type: "text", x: n("x"), y: n("y") };
      break;
    default:
      return { code: "missing" };
  }
  g.objects.push({ id: "", shape, style: "main", label });
  return null;
}

// ---------------------------------------------------------------- deleting

/** Deletes point `id` when nothing builds on it. Its blank mark goes too. */
export function deletePoint(g: Geo, id: string): boolean {
  if (usersOf(g, id).length > 0) return false;
  g.points = g.points.filter((p) => p.id !== id);
  dropBlank(g, id);
  return true;
}

/** Deletes object `i` when no point refers to it. */
export function deleteObject(g: Geo, i: number): boolean {
  const o: GeoObject | undefined = g.objects[i];
  if (!o) return false;
  const id = o.id.trim();
  if (id && usersOf(g, id).length > 0) return false;
  g.objects.splice(i, 1);
  if (id) dropBlank(g, id);
  return true;
}

function dropBlank(g: Geo, id: string) {
  if (!g.blank_labels) return;
  g.blank_labels = g.blank_labels.filter((b) => b !== id);
  if (g.blank_labels.length === 0) delete g.blank_labels;
}

/** Renames a point (ids are what other steps refer to): every reference follows. */
export function renamePoint(g: Geo, from: string, to: string): boolean {
  const next = to.trim();
  if (!next || next === from) return false;
  if (usedIds(g).has(next)) return false;
  const swap = (id: string) => (id === from ? next : id);
  for (const p of g.points) {
    if (p.id === from) p.id = next;
    const d = p.def as Record<string, unknown>;
    for (const k of ["a", "b", "p", "center", "circle", "line", "by"])
      if (typeof d[k] === "string") d[k] = swap(d[k] as string);
  }
  for (const o of g.objects) {
    const s = o.shape as Record<string, unknown>;
    for (const k of ["a", "b", "center", "through", "from", "to", "vertex"])
      if (typeof s[k] === "string") s[k] = swap(s[k] as string);
    if (Array.isArray(s.points)) s.points = (s.points as string[]).map(swap);
  }
  if (g.blank_labels) g.blank_labels = g.blank_labels.map(swap);
  return true;
}

// ---------------------------------------------------------------- blanks

/** Point names and object labels the teacher can leave empty for the student. */
export function geometryBlankChoices(g: Geo): Choice[] {
  const out: Choice[] = [];
  for (const p of g.points)
    if (p.label?.trim() !== "") out.push({ value: p.id, label: pointTitle(p) });
    else if (g.blank_labels?.includes(p.id))
      out.push({ value: p.id, label: pointTitle(p) });
  g.objects.forEach((o, i) => {
    const marked = !!o.id.trim() && !!g.blank_labels?.includes(o.id.trim());
    if ((o.label.trim() || marked) && o.shape.type !== "text")
      out.push({
        value: o.id.trim() || `#${i}`,
        label: o.label.trim()
          ? fill(G.blankOf, {
              name: plainLabel(o.label.trim()),
              what: objectName(g, i),
            })
          : objectName(g, i),
      });
  });
  return out;
}

/**
 * Drops blank marks whose label was cleared or hidden (the box would print with nothing to fill in) and marks
 * whose point or object is gone.
 */
export function pruneGeometryBlanks(g: Geo): void {
  if (!g.blank_labels) return;
  const keep = g.blank_labels.filter((id) => {
    const p = g.points.find((q) => q.id === id);
    if (p) return p.label !== "";
    const o = g.objects.find((q) => q.id.trim() === id);
    return !!o && o.label.trim() !== "";
  });
  if (keep.length === 0) delete g.blank_labels;
  else if (keep.length !== g.blank_labels.length) g.blank_labels = keep;
}

const SUB: Record<string, string> = Object.fromEntries(
  [..."0123456789aehijklmnoprstuvx+-()"].map((c, i) => [
    c,
    [..."₀₁₂₃₄₅₆₇₈₉ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ₊₋₍₎"][i]!,
  ]),
);
const SUP: Record<string, string> = Object.fromEntries(
  [..."0123456789+-()n"].map((c, i) => [c, [..."⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁽⁾ⁿ"][i]!]),
);

/** A label as readable text for lists: `m_a` → mₐ, `x^2` → x² (no markup shown to the teacher). */
export function plainLabel(label: string): string {
  return label.replace(
    /([_^])(\{[^}]*\}|.)/gu,
    (_whole, mark: string, body: string) => {
      const inner = body.startsWith("{") ? body.slice(1, -1) : body;
      const map = mark === "_" ? SUB : SUP;
      const chars = [...inner];
      return chars.every((c) => map[c])
        ? chars.map((c) => map[c]).join("")
        : `${mark === "_" ? "" : "^"}${inner}`;
    },
  );
}

/** Marks or unmarks a blank; objects without an id get one. */
export function setBlank(g: Geo, value: string, on: boolean): void {
  const id = /^#(\d+)$/u.test(value)
    ? ensureObjectId(g, Number(value.slice(1)))
    : value;
  const list = new Set(g.blank_labels ?? []);
  if (on) list.add(id);
  else list.delete(id);
  if (list.size === 0) delete g.blank_labels;
  else g.blank_labels = [...list];
}

export function isBlank(g: Geo, value: string): boolean {
  const m = /^#(\d+)$/u.exec(value);
  const id = m ? g.objects[Number(m[1])]?.id.trim() : value;
  return !!id && (g.blank_labels ?? []).includes(id);
}

// ---------------------------------------------------------------- dragging

/** Hit-region ids of the points that can be dragged (free points). */
export function draggable(g: Geo): Set<string> {
  return new Set(
    g.points.filter((p) => p.def.type === "free").map((p) => `point:${p.id}`),
  );
}

/** Rounds to the snapping grid (0 = off). */
export function snap(v: number, grid: number): number {
  if (grid <= 0) return Math.round(v * 1000) / 1000;
  return Math.round(v / grid) * grid;
}

/**
 * Moves free point `id` by a drag of (dx, dy) in drawing units (y down), using the frame the drawing was made
 * with. Returns false for points that follow others.
 */
export function moveFreePoint(
  g: Geo,
  id: string,
  dx: number,
  dy: number,
  frame: GeometryFrame,
  grid: number,
): boolean {
  const p = g.points.find((q) => q.id === id);
  if (!p || p.def.type !== "free" || !(frame.scale > 0)) return false;
  const { x, y } = p.def;
  const ux = dx / frame.scale;
  const uy = -dy / frame.scale;
  let nx = snap(x + ux, grid);
  let ny = snap(y + uy, grid);
  // A nudge smaller than the grid (an arrow key) would snap back: move one grid step in its direction instead.
  if (
    grid > 0 &&
    nx === snap(x, grid) &&
    ny === snap(y, grid) &&
    (ux !== 0 || uy !== 0)
  ) {
    const big = Math.max(Math.abs(ux), Math.abs(uy));
    if (Math.abs(ux) >= big / 2) nx = snap(x, grid) + Math.sign(ux) * grid;
    if (Math.abs(uy) >= big / 2) ny = snap(y, grid) + Math.sign(uy) * grid;
  }
  p.def = { type: "free", x: nx, y: ny };
  return true;
}

/** True for the figures "Szabad szerkesztésként folytatom" can convert (ADR-023 §3; mirrors the backend). */
export function canConvertToGeometry(spec: {
  kind: string;
  shape?: string;
}): boolean {
  if (spec.kind === "triangle") return true;
  return (
    spec.kind === "shape" &&
    ["parallelogram", "trapezoid", "rhombus", "kite", "rectangle"].includes(
      spec.shape ?? "",
    )
  );
}
