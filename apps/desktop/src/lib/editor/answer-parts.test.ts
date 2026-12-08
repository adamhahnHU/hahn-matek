import type { JsonValue } from "../bindings/serde_json/JsonValue";
import { describe, expect, it } from "vitest";

import { orphanParts, isPerPart, partCount, partLabel, setSlot, singleSpace, spaceAt, toPerPart, toSingle } from "./answer-parts";

const li = (t: string) => ({ type: "listItem", content: [{ type: "paragraph", content: [{ type: "text", text: t }] }] });
const doc = (...content: unknown[]) => ({ type: "doc", content }) as unknown as JsonValue;
const abc = { type: "orderedList", attrs: { start: 1, type: "a" }, content: [li("x"), li("y"), li("z")] };

describe("sub-part detection", () => {
  it("counts sub-parts across single and split top-level a) lists (any count N)", () => {
    expect(partCount(doc({ type: "paragraph" }, abc))).toBe(3);
    expect(partCount(doc({ type: "orderedList", attrs: { type: "1" }, content: [li("1"), li("2")] }))).toBe(0);
    // Split érettségi task: a), b) then a context paragraph then c), d)
    const ab = { type: "orderedList", attrs: { start: 1, type: "a" }, content: [li("a"), li("b")] };
    const cd = { type: "orderedList", attrs: { start: 3, type: "a" }, content: [li("c"), li("d")] };
    expect(partCount(doc(ab, { type: "paragraph" }, cd))).toBe(4);
    expect(partCount(doc(abc, { type: "orderedList", attrs: { start: 4, type: "a" }, content: [li("d"), li("e")] }))).toBe(5);
    expect(partCount(null)).toBe(0);
    expect(partCount({ type: "doc" })).toBe(0);
  });
  it("labels parts like the paper", () => {
    expect([0, 1, 2, 3, 4].map(partLabel)).toEqual(["a)", "b)", "c)", "d)", "e)"]);
  });
});

describe("answer layout", () => {
  const lines = { kind: "lines", count: 3 } as const;
  const grid = { kind: "grid", height_mm: 30 } as const;

  it("sets and clears single slots, keeping parts ordered and the end last", () => {
    let b = setSlot(null, null, grid);
    b = setSlot(b, 1, lines);
    b = setSlot(b, 0, grid);
    expect(b.map((x) => x.part)).toEqual([0, 1, null]);
    b = setSlot(b, 1, { kind: "none" });
    expect(b.map((x) => x.part)).toEqual([0, null]);
    expect(spaceAt(b, 1)).toEqual({ kind: "none" });
    expect(setSlot(b, 0, { kind: "lines", count: 5 }).filter((x) => x.part === 0)).toHaveLength(1);
  });

  it("tells per-part layouts from a common end space and finds orphans", () => {
    expect(isPerPart(null, 3)).toBe(false);
    expect(isPerPart([{ part: null, space: grid }], 3)).toBe(false);
    expect(isPerPart([{ part: 0, space: grid }], 3)).toBe(true);
    expect(isPerPart([{ part: 2, space: grid }], 2)).toBe(false);
    expect(orphanParts([{ part: 2, space: grid }, { part: 0, space: grid }], 2)).toEqual([2]);
  });

  it("switches between one common space and per-part spaces", () => {
    expect(toSingle(null)).toBeNull();
    expect(toSingle(grid)).toEqual([{ part: null, space: grid }]);
    expect(toPerPart(grid, 2)).toEqual([
      { part: 0, space: grid },
      { part: 1, space: grid },
    ]);
    expect(toPerPart({ kind: "none" }, 3).every((b) => b.space.kind === "lines")).toBe(true);
    expect(singleSpace(null)).toBeNull();
    expect(singleSpace([])).toEqual({ kind: "none" });
    expect(singleSpace([{ part: null, space: grid }])).toEqual(grid);
  });
});
