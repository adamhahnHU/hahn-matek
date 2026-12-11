import { describe, expect, it } from "vitest";

import { diagramHandlers, havelHakimi } from "../api/mock/diagrams";
import type { DiagramSpec } from "../bindings/DiagramSpec";
import {
  GALLERY,
  PRESETS,
  filterGallery,
  recentKinds,
  rememberKind,
  searchKey,
} from "./gallery";
import {
  addVertex,
  moveVertex,
  pointCentre,
  fillAt,
  fillCount,
  parseDegrees,
  removeFill,
  setFill,
  parseRaw,
  removeLastVertex,
  renameVertex,
  suggestScale,
  switchChartType,
  toggleEdge,
  nextVertexName,
  type ChartSpecT,
  type GraphSpecT,
} from "./forms";
import { KINDS, defaultSpec } from "./model";
import { THUMBNAILS } from "./mock/samples";

const chart = () => defaultSpec("chart") as ChartSpecT;
const graph = () => defaultSpec("graph") as GraphSpecT;

function memory(): Storage {
  const m = new Map<string, string>();
  return {
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, v),
    removeItem: (k) => void m.delete(k),
    clear: () => m.clear(),
    key: () => null,
    get length() {
      return m.size;
    },
  };
}

describe("diagram gallery", () => {
  it("shows every kind exactly once, each with a sample picture", () => {
    const kinds = GALLERY.flatMap((g) => g.kinds);
    expect([...kinds].sort()).toEqual([...KINDS].sort());
    for (const k of KINDS) expect(THUMBNAILS[k]).toContain("<svg");
  });

  it("every preset builds a spec of its own kind that renders in demo mode", () => {
    for (const p of PRESETS) {
      const spec = p.build();
      expect(spec.kind).toBe(p.kind);
      expect(() => diagramHandlers.render_diagram!({ spec })).not.toThrow();
    }
  });

  it("search is case- and accent-insensitive and matches presets", () => {
    expect(searchKey("Kördiagram")).toBe("kordiagram");
    const pie = filterGallery("kordiagram");
    expect(pie).toEqual([
      { id: "stats", items: [{ kind: "chart", presets: ["pie"] }] },
    ]);
    expect(
      filterGallery("halmaz").flatMap((g) => g.items.map((i) => i.kind)),
    ).toEqual(["venn", "number_line"]);
    expect(filterGallery("nincs ilyen ábra")).toEqual([]);
    expect(filterGallery("").length).toBe(GALLERY.length);
  });

  it("remembers the last three kinds, most recent first", () => {
    const st = memory();
    expect(recentKinds(st)).toEqual([]);
    for (const k of ["venn", "chart", "graph", "chart", "triangle"] as const)
      rememberKind(k, st);
    expect(recentKinds(st)).toEqual(["triangle", "chart", "graph"]);
    st.setItem("hm.diagramStudio.recent", "nem lista");
    expect(recentKinds(st)).toEqual([]);
  });
});

describe("chart form logic", () => {
  it("switching type keeps data and seeds what the new type needs", () => {
    const grouped = switchChartType(chart(), "grouped_bar");
    expect(grouped.series).toHaveLength(2);
    expect(grouped.series[1]!.values).toEqual([0, 0, 0, 0, 0]);
    const pie = switchChartType(grouped, "pie");
    expect(pie.series).toHaveLength(1);
    expect(pie.categories).toEqual(chart().categories);
    expect(switchChartType(chart(), "scatter").points.length).toBeGreaterThan(
      0,
    );
    expect(switchChartType(chart(), "box_plot").raw.length).toBeGreaterThan(0);
  });

  it("suggests a nice scale and parses raw data in Hungarian format", () => {
    expect(suggestScale([12, 15, 9, 18, 14])).toEqual({
      min: 0,
      max: 20,
      step: 5,
    });
    expect(suggestScale([-3, 7])).toEqual({ min: -4, max: 8, step: 2 });
    expect(parseRaw("3; 5; 7,5 8\n10")).toEqual([3, 5, 7.5, 8, 10]);
    expect(parseRaw("3; öt")).toBeNull();
  });
});

describe("chart fills", () => {
  it("spells out the palette before a chosen fill and keeps later ones on removal", () => {
    const s = switchChartType(chart(), "grouped_bar");
    expect(fillCount(s)).toBe(2);
    expect(fillAt(s, 1)).toBe("cross");
    setFill(s, 1, "white");
    expect(s.fills).toEqual(["diagonal", "white"]);
    removeFill(s, 0);
    s.series.shift();
    expect(s.fills).toEqual(["white"]);
    removeFill(s, 0);
    s.series.shift();
    expect(s.fills).toBeUndefined();
    removeFill(s, 0);
    expect(s.fills).toBeUndefined();
  });

  it("counts sectors for a pie, nothing for a line, and forgets fills across that switch", () => {
    const s = switchChartType(chart(), "pie");
    expect(fillCount(s)).toBe(s.categories.length);
    setFill(s, 2, "solid");
    expect(switchChartType(s, "bar").fills).toBeUndefined();
    expect(fillCount(switchChartType(s, "line"))).toBe(0);
  });
});

describe("dragging graph vertices", () => {
  const circle = (x: number, y: number) =>
    `M${x},${y} m-8,0 a8,8 0 1 0 16,0 a8,8 0 1 0 -16,0 Z`;
  const pts = [
    { id: "vertex:A", path: circle(0, -50) },
    { id: "vertex:B", path: circle(43.3, 25) },
    { id: "vertex:C", path: circle(-43.3, 25) },
  ];
  const tri = (): GraphSpecT => ({
    ...graph(),
    vertices: ["A", "B", "C"].map((id) => ({ id, label: "" })),
  });

  it("reads the centre of a hit region", () => {
    expect(pointCentre(circle(-12.5, 7))).toEqual([-12.5, 7]);
    expect(pointCentre("Z")).toBeNull();
  });

  const mm = (x: number) => Math.round((x * 25.4 * 10) / 96) / 10;

  it("pins every vertex where it is drawn, in mm with y up, and moves the dragged one", () => {
    const s = moveVertex(tri(), pts, "B", 10, -5);
    expect(s.layout).toBe("manual");
    expect(s.positions_mm).toBe(true);
    expect(s.vertices.map((v) => v.pos)).toEqual([
      [0, mm(50)],
      [mm(43.3) + mm(10), mm(-25) + mm(5)],
      [mm(-43.3), mm(-25)],
    ]);
  });

  it("adds up quick repeated moves from the stored places, even with a stale drawing", () => {
    let s = moveVertex(tri(), pts, "A", 0, 0);
    for (let k = 0; k < 5; k++) s = moveVertex(s, pts, "A", 3.78, 0);
    expect(s.vertices[0]!.pos![0]).toBeCloseTo(5, 1);
    expect(s.vertices[1]!.pos).toEqual([mm(43.3), mm(-25)]);
  });

  it("leaves the graph alone when a vertex has no drawn place", () => {
    const s = moveVertex(tri(), pts.slice(0, 2), "A", 5, 5);
    expect(s.layout).not.toBe("manual");
  });

  it("puts a new vertex to the right of a manual layout", () => {
    const s = addVertex(moveVertex(tri(), pts, "A", 0, 0));
    expect(s.vertices.at(-1)!.pos![0]).toBeCloseTo(mm(43.3) + mm(43.3), 1);
    expect(addVertex(tri()).vertices.at(-1)).toEqual({ id: "D", label: "" });
  });
});

describe("graph form logic", () => {
  it("toggles an edge by clicking two vertices", () => {
    const g = graph();
    const without = toggleEdge(g, "B", "A");
    expect(
      without.edges.some(
        (e) => (e.a === "A" && e.b === "B") || (e.a === "B" && e.b === "A"),
      ),
    ).toBe(false);
    const back = toggleEdge(without, "A", "B");
    expect(back.edges).toHaveLength(g.edges.length);
  });

  it("renames vertices together with their edges and removes edges of a deleted vertex", () => {
    const g = renameVertex(graph(), 0, "P");
    expect(g.vertices[0]!.id).toBe("P");
    expect(g.edges.filter((e) => e.a === "A" || e.b === "A")).toHaveLength(0);
    expect(
      g.edges.filter((e) => e.a === "P" || e.b === "P").length,
    ).toBeGreaterThan(0);
    const smaller = removeLastVertex(graph());
    expect(smaller.edges.some((e) => e.a === "E" || e.b === "E")).toBe(false);
    expect(nextVertexName(graph())).toBe("F");
  });

  it("degree sequences: parsing and the demo Havel–Hakimi mirror the backend", () => {
    expect(parseDegrees("3, 3, 2 2;2")).toEqual([3, 3, 2, 2, 2]);
    expect(parseDegrees("3, -1")).toBeNull();
    expect(parseDegrees("2,5")).toEqual([2, 5]);
    expect(havelHakimi([2, 2, 2])).toEqual({
      status: "graph",
      edges: [
        [0, 1],
        [0, 2],
        [1, 2],
      ],
    });
    expect(havelHakimi([3, 2, 2])).toEqual({ status: "odd_sum" });
    expect(havelHakimi([3, 1, 2])).toEqual({
      status: "degree_too_large",
      degree: 3,
    });
    expect(havelHakimi([3, 3, 1, 1])).toEqual({ status: "not_graphic" });
    const spec = { ...graph(), edges: [] } as DiagramSpec;
    expect(() => diagramHandlers.render_diagram!({ spec })).not.toThrow();
  });
});
