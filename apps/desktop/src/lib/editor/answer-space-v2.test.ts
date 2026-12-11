/** Structured answer spaces with keys (ADR-027): defaults, summaries and the editor helpers. */
import { describe, expect, it } from "vitest";

import type { AnswerSpace } from "../bindings/AnswerSpace";
import type { DiagramSpec } from "../bindings/DiagramSpec";
import { statementCount } from "./answer-parts";
import {
  ALL_KINDS,
  FIGURE_PRESETS,
  MAX_GRID,
  STRUCTURED_KINDS,
  addGridCol,
  addGridRow,
  answerSummary,
  blankCell,
  boxAxisProblem,
  boxKeyFrom,
  boxTicks,
  choiceKey,
  defaultSpace,
  figurePresetOf,
  figurePresetSpec,
  given,
  gridCols,
  gridRows,
  hasKey,
  removeGridCol,
  removeGridRow,
  setGridValue,
  setStatement,
  solutionStart,
  stepFigureWidth,
  stepStatements,
  switchKind,
  toggleGridCell,
} from "./answer-space";

type Of<K extends AnswerSpace["kind"]> = Extract<AnswerSpace, { kind: K }>;
const as = <K extends AnswerSpace["kind"]>(s: AnswerSpace, k: K): Of<K> => {
  if (s.kind !== k) throw new Error(`expected ${k}, got ${s.kind}`);
  return s as Of<K>;
};
const shadedVenn = (region: string): DiagramSpec => {
  const v = figurePresetSpec("venn2");
  if (v.kind !== "venn") throw new Error("venn");
  return { ...v, shaded: [region] };
};

describe("defaults", () => {
  it("has a default for every kind, including the structured ones", () => {
    for (const k of ALL_KINDS) expect(defaultSpace(k).kind).toBe(k);
    expect(STRUCTURED_KINDS).toEqual(["figure", "table", "box_plot_template", "choice", "true_false"]);
  });

  it("starts structured spaces without a key", () => {
    for (const k of STRUCTURED_KINDS) expect(hasKey(defaultSpace(k))).toBe(false);
    expect(hasKey({ kind: "lines", count: 3 })).toBeNull();
  });

  it("takes the statement count of the task for Igaz/Hamis, else 4, clamped to 12", () => {
    expect(defaultSpace("true_false")).toEqual({ kind: "true_false", count: 4, key: null });
    expect(as(defaultSpace("true_false", { statements: 5 }), "true_false").count).toBe(5);
    expect(as(defaultSpace("true_false", { statements: 40 }), "true_false").count).toBe(12);
    expect(as(switchKind({ kind: "none" }, "true_false", { statements: 3 }), "true_false").count).toBe(3);
  });

  it("starts a 2 × 4 table with a given header row and blank cells to fill", () => {
    const t = as(defaultSpace("table"), "table");
    expect([gridRows(t), gridCols(t)]).toEqual([2, 4]);
    expect(t.cells[0]!.every((c) => c.given !== null)).toBe(true);
    expect(t.cells[1]!.slice(1).every((c) => c.given === null)).toBe(true);
  });

  it("starts a box plot axis 0–10 and a blank two-set Venn figure", () => {
    expect(defaultSpace("box_plot_template")).toEqual({ kind: "box_plot_template", min: 0, max: 10, step: 1, key: null });
    const f = as(defaultSpace("figure"), "figure");
    expect(f.spec).toMatchObject({ kind: "venn", set_count: 2, shaded: [] });
    expect(f.solution_spec).toBeNull();
  });
});

describe("summaries", () => {
  it("describes the structured kinds in Hungarian", () => {
    expect(answerSummary(defaultSpace("choice"))).toBe("Betűjel");
    expect(answerSummary(defaultSpace("true_false"))).toBe("Igaz/hamis, 4 állítás");
    expect(answerSummary(defaultSpace("table"))).toBe("Táblázat, 2 × 4");
    expect(answerSummary(defaultSpace("box_plot_template"))).toBe("Doboz-ábra");
    expect(answerSummary(defaultSpace("figure"))).toBe("Ábra: üres Venn-diagram (2 halmaz)");
    const custom = { ...as(defaultSpace("figure"), "figure"), spec: shadedVenn("ab") };
    expect(answerSummary(custom)).toBe("Ábra");
  });
});

describe("Betűjel", () => {
  it("cleans the typed key", () => {
    expect(choiceKey(" b ")).toBe("B");
    expect(choiceKey("")).toBeNull();
    expect(choiceKey("abcd")).toBe("ABC");
    expect(hasKey({ kind: "choice", label: null, key: "C" })).toBe(true);
  });
});

describe("Igaz/Hamis", () => {
  const tf = (count: number, key: boolean[] | null): Of<"true_false"> => ({ kind: "true_false", count, key });

  it("keeps the answers when statements are added and trims them when removed", () => {
    expect(stepStatements(tf(3, [false, true, false]), 1)).toEqual(tf(4, [false, true, false, true]));
    expect(stepStatements(tf(3, [false, true, false]), -1)).toEqual(tf(2, [false, true]));
    expect(stepStatements(tf(3, null), 1)).toEqual(tf(4, null));
    expect(stepStatements(tf(1, [false]), -1)).toEqual(tf(1, [false]));
    expect(stepStatements(tf(12, null), 1)).toEqual(tf(12, null));
  });

  it("starts the key on the first answer and sets single statements", () => {
    expect(setStatement(tf(3, null), 1, false)).toEqual(tf(3, [true, false, true]));
    expect(setStatement(tf(3, [true, false, true]), 0, false)).toEqual(tf(3, [false, false, true]));
    expect(setStatement(tf(3, null), 5, false)).toEqual(tf(3, null));
  });

  it("counts lettered statements, else the sub-parts of the task", () => {
    const item = (n: number) => ({ type: "listItem", content: [{ type: "paragraph", content: [{ type: "text", text: `${n}` }] }] });
    const upper = { type: "doc", content: [{ type: "orderedList", attrs: { type: "A" }, content: [item(1), item(2), item(3)] }] };
    const lower = { type: "doc", content: [{ type: "orderedList", attrs: { type: "a" }, content: [item(1), item(2)] }] };
    expect(statementCount(upper)).toBe(3);
    expect(statementCount(lower)).toBe(2);
    expect(statementCount({ type: "doc", content: [] })).toBe(0);
  });
});

describe("Táblázat", () => {
  const base = as(defaultSpace("table"), "table");

  it("adds and removes rows and columns within 1 … 12", () => {
    const wider = addGridCol(base);
    expect(gridCols(wider)).toBe(5);
    expect(wider.cells[0]![4]).toEqual(given(""));
    expect(wider.cells[1]![4]).toEqual(blankCell());
    const taller = addGridRow(base);
    expect(gridRows(taller)).toBe(3);
    expect(taller.cells[2]![0]).toEqual(given(""));
    expect(taller.cells[2]![1]).toEqual(blankCell());
    expect(gridCols(removeGridCol(base))).toBe(3);
    expect(gridRows(removeGridRow(base))).toBe(1);

    let t = base;
    for (let i = 0; i < 20; i++) t = addGridCol(addGridRow(t));
    expect([gridRows(t), gridCols(t)]).toEqual([MAX_GRID, MAX_GRID]);
    for (let i = 0; i < 20; i++) t = removeGridCol(removeGridRow(t));
    expect([gridRows(t), gridCols(t)]).toEqual([1, 1]);
  });

  it("toggles a cell between given and blank, carrying the value into the key and back", () => {
    const blank = toggleGridCell(base, 0, 1);
    expect(blank.cells[0]![1]).toEqual(blankCell("-1"));
    expect(toggleGridCell(blank, 0, 1).cells[0]![1]).toEqual(given("-1"));
    expect(toggleGridCell(base, 1, 1).cells[1]![1]).toEqual(given(""));
    expect(toggleGridCell(base, 9, 9)).toBe(base);
  });

  it("types the printed value into given cells and the key into blank ones", () => {
    expect(setGridValue(base, 0, 0, "y").cells[0]![0]).toEqual(given("y"));
    const keyed = setGridValue(base, 1, 2, "0");
    expect(keyed.cells[1]![2]).toEqual(blankCell("0"));
    expect(hasKey(keyed)).toBe(true);
    expect(setGridValue(keyed, 1, 2, " ").cells[1]![2]).toEqual(blankCell(null));
    expect(base.cells[1]![2]).toEqual(blankCell());
  });
});

describe("Doboz-ábra", () => {
  const box = as(defaultSpace("box_plot_template"), "box_plot_template");

  it("checks the axis", () => {
    expect(boxAxisProblem(0, 10, 1)).toBeNull();
    expect(boxAxisProblem(10, 10, 1)).toBe("order");
    expect(boxAxisProblem(0, 10, 0)).toBe("step");
    expect(boxAxisProblem(0, 100, 1)).toBe("ticks");
    expect(boxTicks(0, 2, 0.5)).toEqual([0, 0.5, 1, 1.5, 2]);
    expect(boxTicks(0, 0, 1)).toEqual([]);
  });

  it("stores a key only when all five values are given, ordered and on the axis", () => {
    expect(boxKeyFrom([null, null, null, null, null], box)).toEqual({ key: null, problem: null });
    expect(boxKeyFrom([1, 2, null, 4, 5], box)).toEqual({ key: null, problem: "incomplete" });
    expect(boxKeyFrom([1, 3, 2, 4, 5], box)).toEqual({ key: null, problem: "order" });
    expect(boxKeyFrom([1, 2, 3, 4, 11], box)).toEqual({ key: null, problem: "range" });
    expect(boxKeyFrom([1, 2, 2, 4, 10], box)).toEqual({ key: [1, 2, 2, 4, 10], problem: null });
    expect(hasKey({ ...box, key: [1, 2, 2, 4, 10] })).toBe(true);
  });
});

describe("Ábra", () => {
  it("builds blank presets and recognises them again", () => {
    for (const id of FIGURE_PRESETS) expect(figurePresetOf(figurePresetSpec(id))).toBe(id);
    expect(figurePresetSpec("venn3")).toMatchObject({ kind: "venn", set_count: 3, shaded: [], region_texts: {} });
    expect(figurePresetSpec("number_line")).toMatchObject({ kind: "number_line", intervals: [], blank: "axis_only" });
    expect(figurePresetSpec("coordinate")).toMatchObject({ kind: "coordinate", functions: [], points: [] });
    expect(figurePresetSpec("graph")).toMatchObject({ kind: "graph", blank: "vertices_only" });
    expect(figurePresetSpec("chart")).toMatchObject({ kind: "chart", blank: "axes_only" });
  });

  it("steps the width by 10 mm within 30 … 170", () => {
    expect(stepFigureWidth(null, 1)).toBe(80);
    expect(stepFigureWidth(30, -1)).toBe(30);
    expect(stepFigureWidth(170, 1)).toBe(170);
  });

  it("starts the solution drawing from a copy of the blank figure with the student-draws switch off", () => {
    const blank = figurePresetSpec("number_line");
    expect(solutionStart(blank)).toMatchObject({ kind: "number_line", blank: "none", intervals: [] });
    expect(blank).toMatchObject({ blank: "axis_only" });
    expect(solutionStart(figurePresetSpec("venn3"))).toEqual(figurePresetSpec("venn3"));
  });

  it("has a key once a solution drawing exists", () => {
    const f = as(defaultSpace("figure"), "figure");
    expect(hasKey({ ...f, solution_spec: shadedVenn("a") })).toBe(true);
  });
});

describe("Modellmegoldás kulcsai", () => {
  it("lists keyed spaces once per slot, in sub-part order", async () => {
    const { keyedBlocks } = await import("./answer-space");
    const choice = (key: string | null): AnswerSpace => ({ kind: "choice", label: null, key });
    const out = keyedBlocks([
      { part: null, space: choice("A") },
      { part: 1, space: choice("B") },
      { part: 1, space: choice("C") },
      { part: 0, space: choice(null) },
      { part: null, space: choice("D") },
    ]);
    expect(out.map((b) => [b.part, b.space.kind === "choice" ? b.space.key : null])).toEqual([
      [1, "B"],
      [null, "A"],
    ]);
  });
});
