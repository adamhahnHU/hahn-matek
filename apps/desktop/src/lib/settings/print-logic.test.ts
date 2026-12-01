import { describe, expect, it } from "vitest";

import { defaultPrintPrefs, fontSizeId, fontSizePt, parseMinutes } from "./print-logic";

describe("default print preferences", () => {
  it("come from the backend and hold the three built-in types", () => {
    const p = defaultPrintPrefs();
    expect(p.doc_types.map((d) => d.id)).toEqual(["temazaro", "gyakorlo", "ropdolgozat"]);
    expect(p.doc_types.every((d) => d.builtin)).toBe(true);
    expect(defaultPrintPrefs()).not.toBe(p);
  });
});

describe("font sizes and minutes", () => {
  it("maps the stored size to the three named steps", () => {
    expect([10, 11, 12, 13].map(fontSizeId)).toEqual(["small", "normal", "large", "large"]);
    expect(fontSizePt("small")).toBe(10);
    expect(fontSizePt("large")).toBe(12);
  });

  it("parses working time as whole minutes", () => {
    expect(parseMinutes("45")).toBe(45);
    expect(parseMinutes("45 perc")).toBe(45);
    expect(parseMinutes("")).toBe(0);
    expect(parseMinutes("9999")).toBe(300);
  });
});
