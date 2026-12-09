/**
 * The "Milyen ábrát készítesz?" gallery (plan §1.5): kinds grouped by topic, ready-made presets, recently used kinds
 * first and a search over kind, group and preset names. Presets are pure spec builders on top of `defaultSpec`.
 */
import type { DiagramSpec } from "../bindings/DiagramSpec";
import type { GeometryPreset } from "../bindings/GeometryPreset";
import type { GraphEdge } from "../bindings/GraphEdge";
import { hu } from "../i18n/hu";
import { GEOMETRY_PRESETS } from "./geometryPresets";
import {
  ballsWithoutReplacement,
  coinTwice,
  diceSixThrice,
} from "./treeForms";
import {
  defaultSpec as anyDefault,
  type DiagramKind,
  type SpecOf,
} from "./model";

const defaultSpec = <K extends DiagramKind>(kind: K): SpecOf<K> =>
  anyDefault(kind) as SpecOf<K>;

export type GroupId = keyof typeof hu.diagrams.gallery.groups;
export type PresetId = keyof typeof hu.diagrams.gallery.presets;

export const GALLERY: { id: GroupId; kinds: DiagramKind[] }[] = [
  { id: "functions", kinds: ["coordinate"] },
  { id: "plane", kinds: ["triangle", "shape", "geometry"] },
  { id: "sets", kinds: ["venn", "number_line"] },
  { id: "stats", kinds: ["chart"] },
  { id: "graphs", kinds: ["graph"] },
  { id: "probability", kinds: ["tree"] },
];

const edge = (a: string, b: string, label = ""): GraphEdge => ({
  a,
  b,
  label,
  directed: false,
  style: "solid",
});
const vertices = (ids: string[]) => ids.map((id) => ({ id, label: "" }));
const LETTERS = "ABCDEFGHIJKLMNOPQRST".split("");

function chart(
  build: (s: Extract<DiagramSpec, { kind: "chart" }>) => void,
): DiagramSpec {
  const s = defaultSpec("chart");
  build(s);
  return s;
}

function coordinate(
  build: (s: Extract<DiagramSpec, { kind: "coordinate" }>) => void,
): DiagramSpec {
  const s = defaultSpec("coordinate");
  build(s);
  return s;
}

/** Ready-made starting points, in gallery order per kind. */
export const PRESETS: {
  id: PresetId;
  kind: DiagramKind;
  build: () => DiagramSpec;
}[] = [
  { id: "linear", kind: "coordinate", build: () => defaultSpec("coordinate") },
  {
    id: "parabola",
    kind: "coordinate",
    build: () =>
      coordinate((s) => {
        s.functions = [
          {
            name: "f",
            family: { type: "quadratic", a: 1, b: -2, c: -3 },
            dashed: false,
            show_label: true,
          },
        ];
        s.auto_key_points = true;
      }),
  },
  {
    id: "piecewise",
    kind: "coordinate",
    build: () =>
      coordinate((s) => {
        s.functions = [
          {
            name: "f",
            family: {
              type: "piecewise",
              pieces: [
                {
                  family: { type: "linear", m: 1, b: 2 },
                  domain: {
                    from: { value: -4, closed: true },
                    to: { value: 1, closed: true },
                  },
                },
                {
                  family: { type: "linear", m: 0, b: -1 },
                  domain: {
                    from: { value: 1, closed: false },
                    to: { value: 4, closed: true },
                  },
                },
              ],
            },
            dashed: false,
            show_label: true,
          },
        ];
      }),
  },
  {
    id: "throughPoints",
    kind: "coordinate",
    build: () =>
      coordinate((s) => {
        s.functions = [
          {
            name: "f",
            family: {
              type: "through_points",
              points: [
                [-4, 1],
                [-2, 3],
                [1, 2],
                [4, -2],
              ],
              smooth: true,
            },
            dashed: false,
            show_label: true,
          },
        ];
      }),
  },
  {
    id: "travel",
    kind: "coordinate",
    build: () =>
      coordinate((s) => {
        Object.assign(s, {
          x_min: 0,
          x_max: 30,
          y_min: 0,
          y_max: 600,
          x_step: 5,
          y_step: 100,
          x_title: "idő (perc)",
          y_title: "út (m)",
        });
        s.functions = [
          {
            name: "",
            family: {
              type: "through_points",
              points: [
                [0, 0],
                [10, 300],
                [15, 300],
                [25, 600],
              ],
              smooth: false,
            },
            dashed: false,
            show_label: false,
          },
        ];
      }),
  },
  { id: "bar", kind: "chart", build: () => defaultSpec("chart") },
  {
    id: "pie",
    kind: "chart",
    build: () =>
      chart((s) => {
        s.chart = "pie";
        s.categories = ["busz", "villamos", "gyalog", "kerékpár"];
        s.series = [{ name: "", values: [12, 8, 6, 4] }];
        s.y_title = "";
      }),
  },
  {
    id: "histogram",
    kind: "chart",
    build: () =>
      chart((s) => {
        s.chart = "histogram";
        s.categories = ["[0; 10[", "[10; 20[", "[20; 30[", "[30; 40["];
        s.series = [{ name: "", values: [3, 8, 11, 5] }];
        s.x_title = "pontszám";
        s.y_title = "gyakoriság";
      }),
  },
  {
    id: "boxPlot",
    kind: "chart",
    build: () =>
      chart((s) => {
        s.chart = "box_plot";
        s.raw = [2, 3, 3, 5, 6, 7, 7, 8, 9, 12];
        s.y_title = "pontszám";
      }),
  },
  {
    id: "scatter",
    kind: "chart",
    build: () =>
      chart((s) => {
        s.chart = "scatter";
        s.points = [
          [150, 48],
          [158, 52],
          [163, 57],
          [170, 61],
          [176, 70],
          [182, 74],
        ];
        s.x_title = "magasság (cm)";
        s.y_title = "tömeg (kg)";
      }),
  },
  {
    id: "line",
    kind: "chart",
    build: () =>
      chart((s) => {
        s.chart = "line";
        s.categories = ["jan.", "febr.", "márc.", "ápr.", "máj.", "jún."];
        s.series = [
          { name: "Középhőmérséklet", values: [-1, 1, 6, 11, 16, 20] },
        ];
        s.y_title = "°C";
        s.value_labels = false;
      }),
  },
  {
    id: "graphCycle",
    kind: "graph",
    build: () => ({
      ...defaultSpec("graph"),
      vertices: vertices(LETTERS.slice(0, 6)),
      edges: cycleEdges(LETTERS.slice(0, 6)),
    }),
  },
  {
    id: "graphComplete",
    kind: "graph",
    build: () => ({
      ...defaultSpec("graph"),
      vertices: vertices(LETTERS.slice(0, 5)),
      edges: completeEdges(LETTERS.slice(0, 5)),
    }),
  },
  {
    id: "roadMap",
    kind: "graph",
    build: () => ({
      ...defaultSpec("graph"),
      layout: "manual",
      vertices: [
        { id: "A", label: "Alsófalu", pos: [0, 0] },
        { id: "B", label: "Bükkös", pos: [4, 1] },
        { id: "C", label: "Cserfa", pos: [6, -2] },
        { id: "D", label: "Dombos", pos: [2, -3] },
        { id: "E", label: "Erdőszél", pos: [1.5, 3] },
      ],
      edges: [
        edge("A", "B", "12 km"),
        edge("B", "C", "9 km"),
        edge("A", "D", "8 km"),
        edge("E", "B", "7 km"),
      ],
    }),
  },
  { id: "treeCoin", kind: "tree", build: coinTwice },
  { id: "treeBalls", kind: "tree", build: ballsWithoutReplacement },
  { id: "treeDice", kind: "tree", build: diceSixThrice },
  // Geometry scenes come from the Rust presets (generated file, ADR-023 §2); keys match `GeometryPreset`.
  ...(Object.keys(GEOMETRY_PRESETS) as GeometryPreset[]).map((id) => ({
    id,
    kind: "geometry" as const,
    build: (): DiagramSpec => ({
      kind: "geometry",
      ...structuredClone(GEOMETRY_PRESETS[id]),
    }),
  })),
];

export function cycleEdges(ids: string[]): GraphEdge[] {
  return ids.length < 3
    ? []
    : ids.map((id, i) => edge(id, ids[(i + 1) % ids.length]!));
}

export function completeEdges(ids: string[]): GraphEdge[] {
  return ids.flatMap((a, i) => ids.slice(i + 1).map((b) => edge(a, b)));
}

/** Default vertex names for `n` vertices: A, B, C, … */
export function vertexNames(n: number): string[] {
  return LETTERS.slice(0, Math.max(0, Math.min(20, n)));
}

/** Case- and accent-insensitive match key (`Kördiagram` ~ `kordiagram`). */
export function searchKey(s: string): string {
  return s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

export interface GalleryMatch {
  kind: DiagramKind;
  presets: PresetId[];
}

/** Kinds (with their presets) matching the query, grouped like the gallery; empty groups are dropped. */
export function filterGallery(
  query: string,
): { id: GroupId; items: GalleryMatch[] }[] {
  const T = hu.diagrams;
  const q = searchKey(query.trim());
  return GALLERY.map((g) => {
    const items = g.kinds
      .map((kind): GalleryMatch | null => {
        const presets = PRESETS.filter((p) => p.kind === kind).map((p) => p.id);
        if (!q) return { kind, presets };
        const kindHit =
          searchKey(T.tabs[kind]).includes(q) ||
          searchKey(T.gallery.groups[g.id]).includes(q);
        const hits = presets.filter((id) =>
          searchKey(T.gallery.presets[id]).includes(q),
        );
        if (kindHit) return { kind, presets };
        return hits.length ? { kind, presets: hits } : null;
      })
      .filter((x): x is GalleryMatch => x !== null);
    return { id: g.id, items };
  }).filter((g) => g.items.length > 0);
}

const RECENT_KEY = "hm.diagramStudio.recent";

export function recentKinds(
  storage: Pick<Storage, "getItem"> | null = globalThis.localStorage ?? null,
): DiagramKind[] {
  try {
    const all = GALLERY.flatMap((g) => g.kinds);
    const raw = JSON.parse(storage?.getItem(RECENT_KEY) ?? "[]") as unknown;
    return Array.isArray(raw)
      ? raw
          .filter((k): k is DiagramKind => all.includes(k as DiagramKind))
          .slice(0, 3)
      : [];
  } catch {
    return [];
  }
}

export function rememberKind(
  kind: DiagramKind,
  storage: Pick<
    Storage,
    "getItem" | "setItem"
  > | null = globalThis.localStorage ?? null,
): void {
  try {
    const next = [
      kind,
      ...recentKinds(storage).filter((k) => k !== kind),
    ].slice(0, 3);
    storage?.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    /* private mode or full storage: the gallery simply has no "recent" row */
  }
}
