import { describe, expect, it } from "vitest";

import {
  ANSWER_KINDS,
  answerSummary,
  defaultSpace,
  heightMm,
  presetOf,
  resolveAnswer,
  stepLines,
  stepRange,
  stepTableColumns,
  switchKind,
  withHeightPreset,
} from "./answer-space";

describe("answer space resolution", () => {
  it("prefers the task's own setting, then the sheet's, then the print preference", () => {
    const own = { kind: "grid", height_mm: 30 } as const;
    const sheet = { kind: "lines", count: 4 } as const;
    const prefs = { kind: "blank", height_mm: 60 } as const;
    expect(resolveAnswer(own, sheet, prefs)).toEqual(own);
    expect(resolveAnswer(null, sheet, prefs)).toEqual(sheet);
    expect(resolveAnswer(null, null, prefs)).toEqual(prefs);
    expect(resolveAnswer(undefined, undefined, undefined)).toEqual({ kind: "none" });
  });

  it("has a sensible default for every kind", () => {
    for (const k of ANSWER_KINDS) expect(defaultSpace(k).kind).toBe(k);
    expect(defaultSpace("coordinate")).toEqual({ kind: "coordinate", x_min: -5, x_max: 5, y_min: -5, y_max: 5 });
    expect(defaultSpace("lines")).toEqual({ kind: "lines", count: 6 });
  });

  it("keeps the size when the same kind is picked again, otherwise starts from the default", () => {
    const cur = { kind: "lines", count: 11 } as const;
    expect(switchKind(cur, "lines")).toBe(cur);
    expect(switchKind(cur, "grid")).toEqual({ kind: "grid", height_mm: 60 });
    expect(switchKind(null, "none")).toEqual({ kind: "none" });
  });
});

describe("steppers and presets", () => {
  it("steps the number of lines within 1 … 30", () => {
    expect(stepLines(6, 1)).toBe(7);
    expect(stepLines(1, -1)).toBe(1);
    expect(stepLines(30, 1)).toBe(30);
  });

  it("picks height presets and recognises them again", () => {
    const grid = { kind: "grid", height_mm: 60 } as const;
    expect(presetOf(60)).toBe("medium");
    expect(presetOf(77)).toBeNull();
    expect(heightMm(withHeightPreset(grid, "half"))).toBe(130);
    expect(heightMm(withHeightPreset(grid, "small"))).toBe(30);
    expect(heightMm({ kind: "none" })).toBeNull();
  });

  it("moves coordinate ranges but keeps at least one unit and the ±20 limit", () => {
    const c = { kind: "coordinate", x_min: -5, x_max: 5, y_min: -1, y_max: 0 } as const;
    expect(stepRange(c, "x_max", 1)).toMatchObject({ x_max: 6 });
    expect(stepRange(c, "y_min", 1)).toMatchObject({ y_min: -1 });
    expect(stepRange(c, "y_max", -1)).toMatchObject({ y_max: 0 });
    expect(stepRange({ ...c, x_max: 20 }, "x_max", 1)).toMatchObject({ x_max: 20 });
    expect(stepRange({ ...c, x_min: -20 }, "x_min", -1)).toMatchObject({ x_min: -20 });
  });

  it("adds and removes table columns, continuing a whole-number sequence", () => {
    const t = defaultSpace("value_table");
    if (t.kind !== "value_table") throw new Error("kind");
    expect(stepTableColumns(t, 1).values).toEqual(["-2", "-1", "0", "1", "2", "3"]);
    expect(stepTableColumns(t, -1).values).toEqual(["-2", "-1", "0", "1"]);
    expect(stepTableColumns({ ...t, values: ["1", "2"] }, -1).values).toEqual(["1", "2"]);
    expect(stepTableColumns({ ...t, values: ["a", "b"] }, 1).values).toEqual(["a", "b", ""]);
  });
});

describe("summary text", () => {
  it("describes the setting in Hungarian", () => {
    expect(answerSummary({ kind: "lines", count: 6 })).toBe("6 sor");
    expect(answerSummary({ kind: "none" })).toBe("Nincs");
    expect(answerSummary({ kind: "grid", height_mm: 60 })).toBe("Négyzetrács, közepes");
    expect(answerSummary({ kind: "blank", height_mm: 77 })).toBe("Üres hely, 77 mm");
    expect(answerSummary(defaultSpace("coordinate"))).toBe("Koordináta-rendszer");
  });
});
