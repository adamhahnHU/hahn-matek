import { describe, expect, it } from "vitest";

import {
  alignOf,
  docBlocks,
  docHasSubparts,
  hasAlphaSubparts,
  listMarker,
  mmToPx,
  normalizeSolutionBlocks,
  subpartParagraphEnds,
  type DocNode,
} from "./doc";

const p = (text: string, bold = false): DocNode => ({
  type: "paragraph",
  content: [{ type: "text", text, ...(bold ? { marks: [{ type: "bold" }] } : {}) }],
});

describe("doc helpers", () => {
  it("uses Hungarian sub-part markers", () => {
    expect([0, 1, 2, 3, 4].map((i) => listMarker("a", 1, i))).toEqual(["a)", "b)", "c)", "d)", "e)"]);
    expect(listMarker("a", 1, 26)).toBe("aa)");
    expect(listMarker("1", 3, 0)).toBe("3.");
  });

  it("tolerates odd input", () => {
    expect(docBlocks(null)).toEqual([]);
    expect(docBlocks({ type: "doc", content: [{ type: "paragraph" }, 5] } as never)).toHaveLength(1);
    expect(mmToPx(25.4)).toBe(96);
  });

  it("resolves figure alignment with center fallback", () => {
    expect(alignOf({ type: "figure", attrs: { ref: "f1" } })).toBe("center");
    expect(alignOf({ type: "figure", attrs: { ref: "f1", align: "left" } })).toBe("left");
    expect(alignOf({ type: "figure", attrs: { ref: "f1", align: "right" } })).toBe("right");
    expect(alignOf({ type: "figure", attrs: { ref: "f1", align: "bogus" } })).toBe("center");
  });

  it("detects 4+ paragraph-based sub-parts for per-subpart answer spaces", () => {
    const blocks: DocNode[] = [
      p("Bevezető szöveg."),
      p("a) Első kérdés"),
      { type: "mathDisplay", attrs: { latex: "x^2 = 4" } },
      p("b) Második kérdés"),
      p("c) Harmadik kérdés"),
      p("d) Negyedik kérdés"),
    ];
    expect(hasAlphaSubparts(blocks)).toBe(false);
    expect(docHasSubparts(blocks)).toBe(true);
    expect([...(subpartParagraphEnds(blocks) ?? [])]).toEqual([2, 3, 4, 5]);
  });

  it("normalizes érettségi paragraph-based sub-part solutions into a uniform orderedList", () => {
    const blocks: DocNode[] = [
      p("a)", true),
      { type: "mathDisplay", attrs: { latex: "2x = 6" } },
      p("b) Második lépés", true),
      p("c) Harmadik lépés"),
      p("Válasz: x = 3", true),
    ];
    const norm = normalizeSolutionBlocks(blocks);
    expect(norm).toHaveLength(2);
    expect(norm[0]?.type).toBe("orderedList");
    expect(norm[0]?.attrs).toEqual({ start: 1, type: "a" });
    expect(norm[0]?.content).toHaveLength(3);
    expect(norm[0]?.content?.[0]?.content?.[0]?.type).toBe("mathDisplay");
    expect(norm[1]?.type).toBe("paragraph");
  });
});

