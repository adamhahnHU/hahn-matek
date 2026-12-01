import { describe, expect, it } from "vitest";

import { parseCell } from "./md";

describe("scoring guide cells", () => {
  it("splits text, math, figures and display formulas", () => {
    const b = parseCell("A harmadik szög $(180 - 45 - 70 =)\\ 65^\\circ$-os.\n**b)** *jó*\n\n![háromszög](asset:ut-9-gfig1)\n\n$$x^2 = 4$$");
    expect(b.map((x) => x.kind)).toEqual(["p", "figure", "display"]);
    const p = b[0];
    expect(p?.kind === "p" && p.inlines.map((i) => i.t)).toEqual(["text", "math", "text", "br", "text", "text", "text"]);
    expect(b[1]).toEqual({ kind: "figure", alt: "háromszög", id: "ut-9-gfig1" });
    expect(b[2]).toEqual({ kind: "display", latex: "x^2 = 4" });
  });

  it("is empty for empty cells", () => {
    expect(parseCell(null)).toEqual([]);
    expect(parseCell("  ")).toEqual([]);
  });
});
