import { describe, expect, it } from "vitest";

import type { DiagramSpec } from "../bindings/DiagramSpec";
import { defaultFamily, evaluate, formulaText, switchFamily } from "./formula";
import {
  KINDS,
  VENN_PRESETS,
  defaultSpec,
  inputsFromSides,
  presetRegions,
  pruneRegions,
  switchVennLayout,
  regionIds,
  setBounded,
  sidesFromInputs,
  suggestCaption,
  switchTemplate,
  toggleRegion,
  triangleProblem,
} from "./model";
import { describeProblem } from "./problems";
import { fill, formatHu, parseHu } from "./num";
import { diagramHandlers } from "../api/mock/diagrams";

const preset = (id: string) => {
  const p = VENN_PRESETS.find((x) => x.id === id);
  if (!p) throw new Error(id);
  return p;
};

describe("Hungarian numbers", () => {
  it.each([
    ["2,5", 2.5],
    ["2.5", 2.5],
    ["−3", -3],
    ["-0,25", -0.25],
    ["– 4", -4],
    [",5", 0.5],
    ["+7", 7],
    ["1 000", 1000],
    ["10", 10],
  ])("parses %s", (text, value) => {
    expect(parseHu(text)).toBe(value);
  });

  it.each(["", "  ", "abc", "1,2,3", "2,5,", "1.000,5", "--3", "π"])(
    "rejects %j",
    (text) => {
      expect(parseHu(text)).toBeNull();
    },
  );

  it("parses multiples of π only when asked", () => {
    expect(parseHu("2π", { pi: true })).toBeCloseTo(2 * Math.PI);
    expect(parseHu("π/2", { pi: true })).toBeCloseTo(Math.PI / 2);
    expect(parseHu("−3pi/4", { pi: true })).toBeCloseTo((-3 * Math.PI) / 4);
    expect(parseHu("2π")).toBeNull();
  });

  it.each([
    [2.5, "2,5"],
    [-3, "−3"],
    [0, "0"],
    [-0, "0"],
    [1 / 3, "0,3333"],
    [10, "10"],
    [-0.00001, "0"],
  ])("formats %d as %s", (value, text) => {
    expect(formatHu(value)).toBe(text);
  });

  it("formats π multiples and round-trips", () => {
    expect(formatHu(2 * Math.PI, { pi: true })).toBe("2π");
    expect(formatHu(-Math.PI / 2, { pi: true })).toBe("−π/2");
    expect(formatHu(2.5, { pi: true })).toBe("2,5");
    for (const v of [2.5, -3.75, 0.1, 12, -0.5])
      expect(parseHu(formatHu(v))).toBe(v);
  });

  it("fills templates", () => {
    expect(fill("{a} ∩ {b}", { a: "P", b: "Q" })).toBe("P ∩ Q");
    expect(fill("{x}", {})).toBe("{x}");
  });
});

describe("function formulas", () => {
  it.each([
    [{ type: "linear", m: 2, b: -3 }, "f(x) = 2x − 3"],
    [{ type: "linear", m: -1, b: 0 }, "f(x) = −x"],
    [{ type: "linear", m: 0, b: 0 }, "f(x) = 0"],
    [{ type: "quadratic", a: 1, b: 0, c: -4 }, "f(x) = x² − 4"],
    [{ type: "quadratic", a: 0.5, b: -2, c: 1.5 }, "f(x) = 0,5x² − 2x + 1,5"],
    [{ type: "sqrt", a: 1, h: 0, k: 0 }, "f(x) = √x"],
    [{ type: "abs", a: 1, h: 1, k: 0 }, "f(x) = |x − 1|"],
    [{ type: "abs", a: -2, h: -3, k: 1 }, "f(x) = −2|x + 3| + 1"],
    [{ type: "reciprocal", a: 1, h: 0, k: 0 }, "f(x) = 1/x"],
    [{ type: "sin", a: 1, b: 1, c: 0, d: 0 }, "f(x) = sin(x)"],
    [
      { type: "cos", a: 2, b: 1, c: Math.PI / 2, d: 0 },
      "f(x) = 2 · cos(x − π/2)",
    ],
    [{ type: "exp", base: 2, a: 1, h: 0, k: 0 }, "f(x) = 2^x"],
    [{ type: "log", base: 10, a: 1, h: 0, k: 0 }, "f(x) = lg(x)"],
  ] as const)("%o → %s", (family, text) => {
    expect(formulaText("f", family)).toBe(text);
  });

  it("keeps shared coefficients when switching related families", () => {
    const abs = { type: "abs", a: 3, h: 2, k: -1 } as const;
    expect(switchFamily(abs, "sqrt")).toEqual({
      type: "sqrt",
      a: 3,
      h: 2,
      k: -1,
    });
    expect(switchFamily(abs, "linear")).toEqual(defaultFamily("linear"));
    expect(
      switchFamily({ type: "sin", a: 2, b: 3, c: 1, d: 0 }, "cos"),
    ).toEqual({ type: "cos", a: 2, b: 3, c: 1, d: 0 });
  });
});

describe("triangle form ↔ spec", () => {
  it("right template computes the hypotenuse", () => {
    const sides = sidesFromInputs("right", { a: 6, b: 8, c: 99 });
    expect(sides).toEqual([6, 8, 10]);
    expect(sidesFromInputs("right", { a: 1, b: 2, c: 0 })[2]).toBeCloseTo(
      Math.sqrt(5),
    );
  });

  it("isosceles and equilateral follow the renderer's interpretation", () => {
    expect(sidesFromInputs("isosceles", { a: 5, b: 1, c: 6 })).toEqual([
      5, 5, 6,
    ]);
    expect(sidesFromInputs("equilateral", { a: 4, b: 1, c: 2 })).toEqual([
      4, 4, 4,
    ]);
    expect(sidesFromInputs("general", { a: 4, b: 5, c: 6 })).toEqual([4, 5, 6]);
  });

  it("round-trips inputs for every template", () => {
    for (const t of ["right", "general", "isosceles", "equilateral"] as const) {
      const sides = sidesFromInputs(t, { a: 5, b: 5, c: 6 });
      expect(sidesFromInputs(t, inputsFromSides(t, sides))).toEqual(sides);
    }
  });

  it("detects impossible triangles", () => {
    expect(triangleProblem([1, 2, 3])).toBe("inequality");
    expect(triangleProblem([0, 2, 3])).toBe("non_positive");
    expect(triangleProblem([3, 4, 5])).toBeNull();
  });

  it("switching template keeps a valid triangle", () => {
    for (const t of ["right", "general", "isosceles", "equilateral"] as const) {
      expect(triangleProblem(switchTemplate([6, 8, 10], t))).toBeNull();
      expect(triangleProblem(switchTemplate([2, 2, 30], t))).toBeNull();
    }
  });
});

describe("Venn regions and presets", () => {
  it("lists elementary regions", () => {
    expect(regionIds(2, false)).toEqual(["a", "b", "ab"]);
    expect(regionIds(2, true)).toEqual(["a", "b", "ab", "out"]);
    expect(regionIds(3, true)).toHaveLength(8);
  });

  it.each([
    ["intersect2", ["ab"]],
    ["union2", ["a", "b", "ab"]],
    ["aMinusB", ["a"]],
    ["bMinusA", ["b"]],
    ["symDiff", ["a", "b"]],
    ["complement2", ["out"]],
  ])("2 sets: %s", (id, regions) => {
    expect(presetRegions(preset(id), 2)).toEqual(regions);
  });

  it.each([
    ["intersect3", ["abc"]],
    ["union3", ["a", "b", "c", "ab", "ac", "bc", "abc"]],
    ["ab3", ["ab", "abc"]],
    ["abNotC", ["ab"]],
    ["onlyA3", ["a"]],
    ["complement3", ["out"]],
  ])("3 sets: %s", (id, regions) => {
    expect(presetRegions(preset(id), 3)).toEqual(regions);
  });

  it("toggles and prunes regions", () => {
    expect(toggleRegion(["ab"], "a", 2)).toEqual(["a", "ab"]);
    expect(toggleRegion(["a", "ab"], "ab", 2)).toEqual(["a"]);
    expect(pruneRegions(["a", "abc", "out"], 2, false)).toEqual(["a"]);
  });
});

describe("number line captions", () => {
  it.each([
    [
      { from: { value: -2, closed: true }, to: { value: 5, closed: false } },
      "−2 ≤ x < 5",
    ],
    [{ from: { value: -2, closed: true }, to: null }, "x ≥ −2"],
    [{ from: { value: 1.5, closed: false }, to: null }, "x > 1,5"],
    [{ from: null, to: { value: 3, closed: true } }, "x ≤ 3"],
    [{ from: null, to: null }, "x ∈ ℝ"],
  ])("%o → %s", (iv, caption) => {
    expect(suggestCaption(iv)).toBe(caption);
  });

  it("restores an endpoint when a side becomes bounded again", () => {
    const iv = { from: { value: -2, closed: true }, to: null, label: "" };
    expect(setBounded(iv, "to", true, null).to).toEqual({
      value: 1,
      closed: true,
    });
    expect(setBounded(iv, "to", true, { value: 4, closed: false }).to).toEqual({
      value: 4,
      closed: false,
    });
    expect(setBounded(iv, "from", false, null).from).toBeNull();
  });
});

describe("defaults and the demo renderer", () => {
  it.each(KINDS)("%s default renders", async (kind) => {
    const spec = (await diagramHandlers.default_diagram!({
      kind,
    })) as DiagramSpec;
    expect(spec).toEqual(defaultSpec(kind));
    const out = (await diagramHandlers.render_diagram!({ spec })) as {
      svg: string;
      width: number;
    };
    expect(out.svg).toMatch(/^<svg[^>]+viewBox=/);
    expect(out.width).toBeGreaterThan(0);
  });

  it("rejects an impossible triangle with the backend's error shape", () => {
    const spec: DiagramSpec = {
      ...(defaultSpec("triangle") as Extract<
        DiagramSpec,
        { kind: "triangle" }
      >),
      template: "general",
      sides: [1, 2, 5],
    };
    expect(() => diagramHandlers.render_diagram!({ spec })).toThrow();
    try {
      diagramHandlers.render_diagram!({ spec });
    } catch (e) {
      expect(e).toEqual({
        code: "diagram",
        reason: { code: "invalid_triangle" },
      });
      expect(describeProblem(e, spec).fields).toEqual(["sides"]);
    }
  });

  it("returns one Venn region per elementary region", () => {
    const spec = defaultSpec("venn");
    const regions = diagramHandlers.venn_regions!({ spec }) as {
      id: string;
      path: string;
    }[];
    expect(regions.map((r) => r.id)).toEqual(["a", "b", "ab", "out"]);
    const three = { ...spec, set_count: 3, universe: false } as DiagramSpec;
    expect(
      (diagramHandlers.venn_regions!({ spec: three }) as unknown[]).length,
    ).toBe(7);
  });

  it("hit regions mirror the Venn regions in demo mode", () => {
    const spec = defaultSpec("venn");
    const hits = diagramHandlers.diagram_hit_regions!({ spec }) as {
      id: string;
      kind: string;
    }[];
    expect(hits.map((h) => h.id)).toEqual(["a", "b", "ab", "out"]);
    expect(hits.every((h) => h.kind === "region")).toBe(true);
    expect(
      diagramHandlers.diagram_hit_regions!({ spec: defaultSpec("triangle") }),
    ).toEqual([]);
  });

  it("every function family renders", () => {
    for (const type of [
      "linear",
      "quadratic",
      "sqrt",
      "abs",
      "reciprocal",
      "sin",
      "cos",
      "exp",
      "log",
    ] as const) {
      const base = defaultSpec("coordinate") as Extract<
        DiagramSpec,
        { kind: "coordinate" }
      >;
      const spec: DiagramSpec = {
        ...base,
        auto_key_points: true,
        functions: [
          {
            name: "g",
            family: defaultFamily(type),
            dashed: true,
            show_label: true,
          },
        ],
      };
      expect(() => diagramHandlers.render_diagram!({ spec })).not.toThrow();
    }
  });

  it("every shape renders", () => {
    for (const shape of [
      "parallelogram",
      "trapezoid",
      "rhombus",
      "kite",
      "rectangle",
      "cube",
      "cuboid",
      "cylinder",
      "pyramid",
      "cone",
      "sphere",
    ] as const) {
      const spec = {
        ...defaultSpec("shape"),
        shape,
        show_height: true,
        show_radius: true,
        labels: { a: "a", m: "m", r: "r", s: "s", d: "d" },
      } as DiagramSpec;
      expect(() => diagramHandlers.render_diagram!({ spec })).not.toThrow();
    }
  });
});

describe("named-only families (piecewise, through points)", () => {
  it("evaluate like the Rust renderer, honouring open ends", () => {
    const pw = defaultFamily("piecewise");
    expect(evaluate(pw, 0)).toBe(2);
    expect(evaluate(pw, 1)).toBe(3);
    expect(evaluate(pw, 2)).toBe(-1);
    expect(evaluate(pw, 5)).toBeNaN();
    const tp = defaultFamily("through_points");
    expect(evaluate(tp, -1)).toBeCloseTo(3);
    expect(evaluate(tp, 5)).toBeNaN();
    // Monotone between nodes: no overshoot above the peak node.
    for (let x = -4; x <= 4; x += 0.1)
      expect(evaluate(tp, x)).toBeLessThanOrEqual(3 + 1e-9);
    expect(formulaText("f", tp)).toBe("f");
  });

  it("render in demo mode", () => {
    const spec = {
      ...defaultSpec("coordinate"),
      functions: [
        {
          name: "f",
          family: defaultFamily("piecewise"),
          dashed: false,
          show_label: true,
        },
      ],
    } as DiagramSpec;
    expect(() => diagramHandlers.render_diagram!({ spec })).not.toThrow();
  });
});

describe("A.7: Venn layouts and number line extensions (demo renderer)", () => {
  const render = (spec: DiagramSpec) => diagramHandlers.render_diagram!({ spec }) as { svg: string };

  it("lists only the regions that exist in the layout", () => {
    expect(regionIds(2, true, "nested")).toEqual(["a", "ab", "out"]);
    expect(regionIds(3, false, "nested")).toEqual(["a", "ab", "abc"]);
    expect(regionIds(2, true, "disjoint")).toEqual(["a", "b", "out"]);
    expect(regionIds(3, true)).toHaveLength(8);
    expect(pruneRegions(["b", "ab"], 2, true, "nested")).toEqual(["ab"]);
    expect(toggleRegion([], "ab", 2, "nested")).toEqual(["ab"]);
  });

  it("restores the shading a layout switch pruned when switching straight back", () => {
    const there = switchVennLayout(["b", "ab"], 2, true, "standard", "nested", null);
    expect(there.shaded).toEqual(["ab"]);
    const back = switchVennLayout(there.shaded, 2, true, "nested", "standard", there.stash);
    expect(back.shaded).toEqual(["b", "ab"]);
    // An edit in between wins: the stash is not used.
    const edited = switchVennLayout(["a"], 2, true, "nested", "standard", there.stash);
    expect(edited.shaded).toEqual(["a"]);
  });

  it("draws every layout and boxed names", () => {
    for (const layout of ["standard", "nested", "disjoint"] as const) {
      for (const n of [2, 3]) {
        const spec = { ...defaultSpec("venn"), set_count: n, layout, boxed_names: true } as DiagramSpec;
        expect(render(spec).svg).toContain("<rect");
      }
    }
  });

  it("stacks four intervals, marks points and can hide everything but the axis", () => {
    const iv = (a: number, b: number) => ({ from: { value: a, closed: true }, to: { value: b, closed: false }, label: "" });
    const intervals = [iv(-3, 1), iv(-2, 2), iv(0, 3), iv(1, 4)];
    const base = {
      ...defaultSpec("number_line"),
      intervals,
      points: [{ value: 0, closed: false, label: "P" }],
    } as DiagramSpec;
    const full = render(base).svg;
    expect(full).toContain(">P<");
    const only = render({ ...base, blank: "axis_only" } as DiagramSpec).svg;
    expect(only).not.toContain(">P<");
    expect(only.length).toBeLessThan(full.length);
    expect(() => render({ ...base, intervals: [...intervals, iv(0, 1)] } as DiagramSpec)).toThrow();
  });
});
