import { describe, expect, it } from "vitest";

import type { CoordinateSpec } from "../bindings/CoordinateSpec";
import type { FunctionPlot } from "../bindings/FunctionPlot";
import { hu } from "../i18n/hu";
import {
  addObject,
  coordinateProblem,
  endKind,
  lineStyleOf,
  nextFunctionName,
  nextLineStyle,
  nextVertexLabel,
  setEndKind,
  setEndValue,
  setLineStyle,
  usesDemoUnsupported,
} from "./coordForms";

const P = hu.diagrams.problems;

function base(): CoordinateSpec {
  return {
    x_min: -5,
    x_max: 5,
    y_min: -5,
    y_max: 5,
    grid: true,
    tick_labels: true,
    functions: [],
    points: [],
    auto_key_points: false,
  };
}

const fn = (
  family: FunctionPlot["family"],
  extra: Partial<FunctionPlot> = {},
): FunctionPlot => ({
  name: "f",
  family,
  dashed: false,
  show_label: true,
  ...extra,
});

describe("line styles", () => {
  it("stores solid and dashed the old way, others in `line`", () => {
    const f = fn({ type: "linear", m: 1, b: 0 });
    setLineStyle(f, "dashed");
    expect(f).toMatchObject({ dashed: true });
    expect(f.line).toBeUndefined();
    setLineStyle(f, "dotted");
    expect(f).toMatchObject({ dashed: false, line: "dotted" });
    expect(lineStyleOf(f)).toBe("dotted");
    setLineStyle(f, "solid");
    expect(f.line).toBeUndefined();
    expect(lineStyleOf(f)).toBe("solid");
  });

  it("gives each new function the next free name and pattern", () => {
    const fns = [
      fn({ type: "linear", m: 1, b: 0 }),
      fn({ type: "linear", m: 1, b: 0 }, { name: "g", dashed: true }),
    ];
    expect(nextFunctionName(fns)).toBe("h");
    expect(nextLineStyle(fns)).toBe("dotted");
  });
});

describe("domain ends", () => {
  it("switches between closed, open and unbounded", () => {
    let d = setEndKind({}, "from", "closed", -2);
    expect(d.from).toEqual({ value: -2, closed: true });
    d = setEndValue(d, "from", 1);
    d = setEndKind(d, "from", "open", -2);
    expect(d.from).toEqual({ value: 1, closed: false });
    expect(endKind(d.from)).toBe("open");
    d = setEndKind(d, "from", "none", -2);
    expect(d.from).toBeUndefined();
    expect(endKind(d.to)).toBe("none");
  });
});

describe("objects", () => {
  it("adds every kind with defaults", () => {
    const s = base();
    for (const k of [
      "lines",
      "segments",
      "polygons",
      "circles",
      "vectors",
    ] as const)
      addObject(s, k);
    expect(s.lines).toHaveLength(1);
    expect(s.polygons?.[0]?.vertex_labels).toEqual(["A", "B", "C"]);
    expect(usesDemoUnsupported(s)).toBe(true);
    expect(usesDemoUnsupported(base())).toBe(false);
    expect(nextVertexLabel(["A", "B", "D"])).toBe("C");
  });
});

describe("refusal diagnosis", () => {
  it("points at the plotted range first", () => {
    const s = { ...base(), x_min: 3, x_max: 1 };
    expect(coordinateProblem(s, "invalid_range")).toEqual({
      message: P.coordinateRange,
      fields: ["x"],
    });
  });

  it("explains overlapping pieces", () => {
    const s = base();
    s.functions = [
      fn({
        type: "piecewise",
        pieces: [
          {
            family: { type: "linear", m: 1, b: 0 },
            domain: {
              from: { value: 0, closed: true },
              to: { value: 2, closed: true },
            },
          },
          {
            family: { type: "linear", m: 0, b: 1 },
            domain: {
              from: { value: 2, closed: true },
              to: { value: 4, closed: true },
            },
          },
        ],
      }),
    ];
    expect(coordinateProblem(s, "invalid_range")).toEqual({
      message: P.domainProblem,
      fields: ["functions", "fn0"],
    });
  });

  it("explains through-points order and counts", () => {
    const s = base();
    s.functions = [
      fn({ type: "linear", m: 1, b: 0 }),
      fn({
        type: "through_points",
        points: [
          [0, 0],
          [0, 1],
        ],
        smooth: true,
      }),
    ];
    expect(coordinateProblem(s, "invalid_dimension")).toEqual({
      message: P.throughOrder,
      fields: ["functions", "fn1"],
    });
    s.functions[1] = fn({
      type: "through_points",
      points: [[0, 0]],
      smooth: true,
    });
    expect(coordinateProblem(s, "invalid_count").message).toBe(P.throughCount);
  });

  it("explains a bad base, steps and objects", () => {
    const s = base();
    s.functions = [fn({ type: "log", base: 1, a: 1, h: 0, k: 0 })];
    expect(coordinateProblem(s, "invalid_dimension").message).toBe(
      hu.diagrams.coordinate.baseHint,
    );
    const t = { ...base(), x_step: 0.01 };
    expect(coordinateProblem(t, "invalid_range")).toEqual({
      message: P.stepProblem,
      fields: ["steps"],
    });
    const o = base();
    o.circles = [
      { center: [0, 0], r: -1, label: "", style: "solid", show_center: false },
    ];
    expect(coordinateProblem(o, "invalid_dimension")).toEqual({
      message: P.objectData,
      fields: ["objects"],
    });
    expect(coordinateProblem(o, "invalid_count")).toEqual({
      message: P.objectCount,
      fields: ["objects"],
    });
  });
});
