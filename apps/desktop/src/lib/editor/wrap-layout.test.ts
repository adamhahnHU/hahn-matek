import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import {
  TWO_COLUMN_MM,
  figureAttrsPatch,
  firstBelow,
  maxWrapWidthMm,
  snapTextWidthMm,
  wrapControls,
  wrapRegions,
  wrapSplit,
  type WrapBlock,
  type WrapInput,
} from "./wrap-layout";

interface Vector {
  name: string;
  blocks: WrapBlock[];
  expect: { wrapped: boolean; beside: number };
  [k: string]: unknown;
}

const VECTORS_PATH = fileURLToPath(new URL("../../../../../crates/export/tests/fixtures/wrap_vectors.json", import.meta.url));
const vectors = JSON.parse(readFileSync(VECTORS_PATH, "utf8")) as {
  defaults: Omit<WrapInput, "blocks">;
  cases: Vector[];
};

describe("wrapSplit — shared vectors with the print template (ADR-026)", () => {
  it("has vectors", () => {
    expect(vectors.cases.length).toBeGreaterThan(5);
  });

  it.each(vectors.cases.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const { name: _n, expect: want, blocks, ...overrides } = c;
    const input = { ...vectors.defaults, ...overrides, blocks } as WrapInput;
    expect(wrapSplit(input)).toEqual(want);
  });

  it("uses the same constants as print (60 mm text, 4 mm gap)", () => {
    // 170,08 pt = 60 mm and 11,34 pt = 4 mm in the vectors.
    expect(vectors.defaults.minText / 2.8346).toBeCloseTo(60, 1);
    expect(vectors.defaults.gap / 2.8346).toBeCloseTo(4, 1);
  });
});

describe("wrap candidates (print side's wrap_units)", () => {
  it("takes paragraphs, bullet lists, tables and ordered-list items until a stopper", () => {
    const regions = wrapRegions([
      { type: "figure", wrapSide: "right" },
      { type: "paragraph" },
      { type: "orderedList", items: 2 },
      { type: "table" },
      { type: "bulletList" },
      { type: "mathDisplay" },
      { type: "paragraph" },
    ]);
    expect(regions).toEqual([
      {
        figure: 0,
        side: "right",
        units: [
          { block: 1, endsRegion: false },
          { block: 2, item: 0, endsRegion: false },
          { block: 2, item: 1, endsRegion: false },
          { block: 3, endsRegion: false },
          { block: 4, endsRegion: false },
        ],
        after: { block: 5 },
      },
    ]);
  });

  it("an answer space ends the candidates (inside a list: the next item starts below)", () => {
    const [r] = wrapRegions([
      { type: "figure", wrapSide: "left" },
      { type: "orderedList", items: 3, itemEnds: [false, true, false] },
      { type: "paragraph" },
    ]);
    expect(r?.units).toEqual([
      { block: 1, item: 0, endsRegion: false },
      { block: 1, item: 1, endsRegion: true },
    ]);
    expect(r?.after).toEqual({ block: 1, item: 2 });
    expect(firstBelow(r!, 1)).toEqual({ block: 1, item: 1 });
    expect(firstBelow(r!, 2)).toEqual({ block: 1, item: 2 });
  });

  it("no region for unwrapped figures, a wrapped last block, or a stopper right after the figure", () => {
    expect(wrapRegions([{ type: "figure", wrapSide: null }, { type: "paragraph" }])).toEqual([]);
    expect(wrapRegions([{ type: "paragraph" }, { type: "figure", wrapSide: "right" }])).toEqual([]);
    expect(wrapRegions([{ type: "figure", wrapSide: "right" }, { type: "figure", wrapSide: null }])).toEqual([]);
    expect(wrapRegions([{ type: "figure", wrapSide: "right" }, { type: "figureRow" }, { type: "paragraph" }])).toEqual([]);
  });

  it("a paragraph with an answer ends the region at the end of the task", () => {
    const [r] = wrapRegions([
      { type: "figure", wrapSide: "right" },
      { type: "paragraph", endsRegion: true },
    ]);
    expect(r?.after).toBeNull();
    expect(firstBelow(r!, 1)).toBeNull();
  });
});

describe("figure attributes and the wrap toolbar", () => {
  it("centering a figure turns wrapping off", () => {
    expect(figureAttrsPatch({ ref: "a", align: "right", wrap: true }, { align: "center" })).toEqual({
      ref: "a",
      align: "center",
      wrap: false,
    });
    expect(figureAttrsPatch({ ref: "a", align: "right", wrap: true }, { align: "left" })["wrap"]).toBe(true);
    expect(figureAttrsPatch({ ref: "a", align: "center" }, { wrap: true })["wrap"]).toBe(false);
    expect(figureAttrsPatch({ ref: "a", align: "center" }, { align: "right", wrap: true })["wrap"]).toBe(true);
  });

  it("snaps the measured text width to one or two columns", () => {
    expect(snapTextWidthMm(169.6)).toBe(170);
    expect(snapTextWidthMm(78)).toBe(TWO_COLUMN_MM);
    expect(snapTextWidthMm(0)).toBe(170);
    expect(maxWrapWidthMm(170)).toBe(106);
  });

  it("offers the toggle only for left/right figures", () => {
    expect(wrapControls({ align: "center", wrap: false, widthMm: 45, textWidthMm: 170 }).showToggle).toBe(false);
    const c = wrapControls({ align: "left", wrap: true, widthMm: 45, textWidthMm: 170 });
    expect(c).toMatchObject({ showToggle: true, on: true, tooWide: false, offerShrink: false, presetActive: false });
    expect(wrapControls({ align: "right", wrap: true, widthMm: 45, textWidthMm: 170 }).presetActive).toBe(true);
  });

  it("a figure wider than 106 mm cannot wrap; 55 mm is offered", () => {
    const c = wrapControls({ align: "right", wrap: true, widthMm: 115, textWidthMm: 170 });
    expect(c).toMatchObject({ tooWide: true, offerShrink: true, presetActive: false, maxWidthMm: 106 });
    expect(wrapControls({ align: "right", wrap: false, widthMm: 106, textWidthMm: 170 }).tooWide).toBe(false);
  });

  it("one column of a two-column sheet has no room for wrapping", () => {
    const c = wrapControls({ align: "right", wrap: true, widthMm: 45, textWidthMm: TWO_COLUMN_MM });
    expect(c).toMatchObject({ showToggle: false, noRoom: true, offerShrink: false });
  });
});

describe("wrap controls inside a list item or table cell", () => {
  it("offers nothing: wrap is task-level only, as in print", () => {
    const c = wrapControls({ align: "right", wrap: true, widthMm: 50, textWidthMm: 170, nested: true });
    expect(c).toMatchObject({ showToggle: false, nested: true, noRoom: true });
  });
});
