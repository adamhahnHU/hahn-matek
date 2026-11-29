import { describe, expect, it } from "vitest";

import { docBlocks, listMarker, mmToPx } from "./doc";

describe("doc helpers", () => {
  it("uses Hungarian sub-part markers", () => {
    expect([0, 1, 2].map((i) => listMarker("a", 1, i))).toEqual(["a)", "b)", "c)"]);
    expect(listMarker("a", 1, 26)).toBe("aa)");
    expect(listMarker("1", 3, 0)).toBe("3.");
  });
  it("tolerates odd input", () => {
    expect(docBlocks(null)).toEqual([]);
    expect(docBlocks({ type: "doc", content: [{ type: "paragraph" }, 5] } as never)).toHaveLength(1);
    expect(mmToPx(25.4)).toBe(96);
  });
});
