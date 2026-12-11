import { describe, expect, it } from "vitest";

import { hu } from "../i18n/hu";
import {
  TOOLS,
  applyTool,
  canConvertToGeometry,
  deleteObject,
  deletePoint,
  describePoint,
  draggable,
  ensureObjectId,
  geometryBlankChoices,
  isBlank,
  moveFreePoint,
  nextPointId,
  objectName,
  parsePointList,
  plainLabel,
  pruneGeometryBlanks,
  renamePoint,
  setBlank,
  toolDefaults,
  usersOf,
  type Geo,
} from "./geometry";
import { GEOMETRY_PRESETS, REGULAR_POLYGONS } from "./geometryPresets";
import { defaultSpec } from "./model";
import { describeProblem } from "./problems";

const base = () => defaultSpec("geometry") as Geo;
const tool = (id: string) => TOOLS.find((t) => t.id === id)!;

describe("geometry names", () => {
  it("names objects and dependent points in Hungarian", () => {
    const g = base();
    expect(objectName(g, 1)).toBe("ABCD sokszög");
    expect(objectName(g, 2)).toBe("DT szakasz");
    expect(objectName(g, 3)).toBe("Derékszög jele (T)");
    expect(describePoint(g, g.points[4]!)).toBe(
      "D merőleges vetülete erre: AB szakasz",
    );
    expect(describePoint(g, g.points[0]!)).toBe("szabad pont (0; 0)");
    const k = structuredClone(GEOMETRY_PRESETS.tangent) as Geo;
    expect(objectName(k, 0)).toBe("k kör");
  });

  it("every preset object has a name and no raw markup", () => {
    for (const p of Object.values(GEOMETRY_PRESETS)) {
      const g = { kind: "geometry", ...p } as Geo;
      g.objects.forEach((_, i) => {
        const name = objectName(g, i);
        expect(name.length).toBeGreaterThan(0);
        expect(name).not.toMatch(/\\/u);
      });
    }
    expect(Object.keys(REGULAR_POLYGONS)).toHaveLength(10);
  });
});

describe("references and deleting", () => {
  it("refuses to delete what other steps build on", () => {
    const g = base();
    expect(usersOf(g, "D")).toEqual([
      "T pont",
      "ABCD sokszög",
      "DT szakasz",
      "Derékszög jele (T)",
    ]);
    expect(deletePoint(g, "D")).toBe(false);
    expect(deleteObject(g, 0)).toBe(false); // "ab" carries the foot T
    expect(deleteObject(g, 4)).toBe(true);
    expect(g.objects).toHaveLength(4);
  });

  it("renames a point everywhere and refuses taken names", () => {
    const g = base();
    expect(renamePoint(g, "A", "B")).toBe(false);
    expect(renamePoint(g, "A", "P")).toBe(true);
    expect(g.points[0]!.id).toBe("P");
    expect(objectName(g, 1)).toBe("PBCD sokszög");
    expect(objectName(g, 0)).toBe("PB szakasz");
  });

  it("parses point lists by name", () => {
    const g = base();
    expect(parsePointList(g, "ABC")).toEqual({ ids: ["A", "B", "C"] });
    expect(parsePointList(g, "A, B, T")).toEqual({ ids: ["A", "B", "T"] });
    expect(parsePointList(g, "ABX")).toEqual({ unknown: "X" });
  });

  it("gives objects ids on demand", () => {
    const g = base();
    expect(ensureObjectId(g, 2)).toBe("dt");
    expect(ensureObjectId(g, 2)).toBe("dt");
    expect(nextPointId(g)).toBe("E");
  });
});

describe("tools", () => {
  it("adds points and objects", () => {
    const g = base();
    expect(applyTool(g, tool("midpoint"), { a: "A", b: "C" })).toBeNull();
    expect(g.points.at(-1)).toMatchObject({
      id: "E",
      def: { type: "midpoint", a: "A", b: "C" },
    });
    expect(applyTool(g, tool("polygon"), { points: "ACD" })).toBeNull();
    expect(g.objects.at(-1)!.shape).toEqual({
      type: "polygon",
      points: ["A", "C", "D"],
    });
    expect(applyTool(g, tool("foot"), { p: "C", line: "#0" })).toBeNull();
    expect(g.points.at(-1)!.def).toEqual({ type: "foot", p: "C", line: "ab" });
    expect(
      applyTool(g, tool("angle"), {
        from: "B",
        vertex: "A",
        to: "D",
        arcs: 2,
        label: "α",
      }),
    ).toBeNull();
    expect(g.objects.at(-1)).toMatchObject({
      label: "α",
      shape: { type: "angle_mark", arcs: 2 },
    });
  });

  it("explains what is wrong", () => {
    const g = base();
    expect(applyTool(g, tool("segment"), { a: "A", b: "A" })).toEqual({
      code: "same_points",
    });
    expect(applyTool(g, tool("polygon"), { points: "AB" })).toEqual({
      code: "too_few_points",
    });
    expect(applyTool(g, tool("polygon"), { points: "ABQ" })).toEqual({
      code: "unknown_point",
      name: "Q",
    });
    expect(applyTool(g, tool("text"), { x: 0, y: 0, label: "" })).toEqual({
      code: "missing",
    });
  });

  it("starts with sensible defaults and Hungarian labels", () => {
    const g = base();
    for (const t of TOOLS) {
      expect(hu.diagrams.geometry.tools[t.id]).toBeTruthy();
      const v = toolDefaults(g, t);
      for (const f of t.fields) {
        expect(
          hu.diagrams.geometry.fields[
            f.key as keyof typeof hu.diagrams.geometry.fields
          ],
        ).toBeTruthy();
        expect(v[f.key]).not.toBeUndefined();
      }
    }
    expect(toolDefaults(g, tool("segment"))).toMatchObject({ a: "A", b: "B" });
    expect(TOOLS.filter((t) => t.main)).toHaveLength(10);
  });
});

describe("dragging", () => {
  const frame = { scale: 20, origin_x: 0, origin_y: 0 };
  it("moves free points in scene units with snapping", () => {
    const g = base();
    expect(draggable(g).has("point:A")).toBe(true);
    expect(draggable(g).has("point:T")).toBe(false);
    expect(moveFreePoint(g, "A", 21, -9, frame, 0.5)).toBe(true);
    expect(g.points[0]!.def).toEqual({ type: "free", x: 1, y: 0.5 });
    expect(moveFreePoint(g, "T", 10, 10, frame, 0.5)).toBe(false);
  });
});

describe("blanks", () => {
  it("offers labelled points and objects", () => {
    const g = base();
    const choices = geometryBlankChoices(g);
    expect(choices.map((c) => c.value)).toContain("#2");
    setBlank(g, "#2", true);
    expect(g.blank_labels).toEqual(["dt"]);
    expect(isBlank(g, "#2")).toBe(true);
    setBlank(g, "#2", false);
    expect(g.blank_labels).toBeUndefined();
  });
});

describe("problems", () => {
  it("names the failing step and points at its row", () => {
    const g = base();
    const err = {
      code: "diagram",
      reason: { code: "construction_failed", id: "T", reason: "degenerate" },
    };
    const p = describeProblem(err, g);
    expect(p.message).toBe(
      "T pont: két pont egybeesik, így nem szerkeszthető meg. Mozgasd szét a pontokat.",
    );
    expect(p.fields).toContain("T");
    const obj = describeProblem(
      {
        code: "diagram",
        reason: { code: "unknown_reference", id: "object:2" },
      },
      g,
    );
    expect(obj.message.startsWith("DT szakasz:")).toBe(true);
  });

  it("knows which figures convert", () => {
    expect(canConvertToGeometry(defaultSpec("triangle"))).toBe(true);
    expect(canConvertToGeometry({ kind: "shape", shape: "kite" })).toBe(true);
    expect(canConvertToGeometry({ kind: "shape", shape: "cube" })).toBe(false);
    expect(canConvertToGeometry(defaultSpec("venn"))).toBe(false);
  });
});

describe("review fixes", () => {
  const frame = { scale: 30, origin_x: 0, origin_y: 0 };
  it("an arrow key moves one grid step while snapping", () => {
    const g = base();
    // 4 px at scale 30 is far below half a unit: without the fix it would snap back.
    expect(moveFreePoint(g, "B", 4, 0, frame, 0.5)).toBe(true);
    expect(g.points[1]!.def).toEqual({ type: "free", x: 8.5, y: 0 });
    expect(moveFreePoint(g, "B", 0, 4, frame, 0.5)).toBe(true);
    expect(g.points[1]!.def).toEqual({ type: "free", x: 8.5, y: -0.5 });
  });

  it("drops blanks whose label was cleared, and keeps marked items listed", () => {
    const g = base();
    setBlank(g, "#2", true);
    expect(geometryBlankChoices(g).some((c) => c.value === "dt")).toBe(true);
    g.objects[2]!.label = "";
    expect(geometryBlankChoices(g).some((c) => c.value === "dt")).toBe(true);
    pruneGeometryBlanks(g);
    expect(g.blank_labels).toBeUndefined();
    setBlank(g, "A", true);
    g.points[0]!.label = "";
    pruneGeometryBlanks(g);
    expect(g.blank_labels).toBeUndefined();
  });

  it("shows indices as readable text", () => {
    expect(plainLabel("m_a")).toBe("mₐ");
    expect(plainLabel("x^2")).toBe("x²");
    expect(plainLabel("s_{12}")).toBe("s₁₂");
    expect(plainLabel("5 cm")).toBe("5 cm");
  });

  it("refuses a circle without a positive radius", () => {
    expect(
      applyTool(base(), tool("circle"), { center: "A", r: 0, label: "" }),
    ).toEqual({ code: "bad_radius" });
  });
});
