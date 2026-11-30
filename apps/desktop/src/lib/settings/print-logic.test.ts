import { describe, expect, it } from "vitest";

import { ALL_HEADER_FIELDS, checklist, defaultPrintPrefs, effectiveHeaderFields, fontSizeId, fontSizePt, moveField, parseMinutes, toggleField } from "./print-logic";

describe("header field checklist", () => {
  it("lists the selected fields in print order first, then the rest", () => {
    const rows = checklist(["date", "name"]);
    expect(rows.slice(0, 2)).toEqual([
      { field: "date", on: true },
      { field: "name", on: true },
    ]);
    expect(rows.slice(2).every((r) => !r.on)).toBe(true);
    expect(rows).toHaveLength(ALL_HEADER_FIELDS.length);
  });

  it("moves a field up and down and stops at the ends", () => {
    const l = ["name", "class", "date"] as const;
    expect(moveField(l, "class", -1)).toEqual(["class", "name", "date"]);
    expect(moveField(l, "class", 1)).toEqual(["name", "date", "class"]);
    expect(moveField(l, "name", -1)).toEqual([...l]);
    expect(moveField(l, "date", 1)).toEqual([...l]);
    expect(moveField(l, "grade", 1)).toEqual([...l]);
  });

  it("ticks a field on at its natural place and off again", () => {
    expect(toggleField(["name", "date"], "class", true)).toEqual(["name", "class", "date"]);
    expect(toggleField(["name", "date"], "grade", true)).toEqual(["name", "date", "grade"]);
    expect(toggleField(["name", "date"], "name", false)).toEqual(["date"]);
    expect(toggleField(["name"], "name", true)).toEqual(["name"]);
  });

  it("keeps a custom order when another field is ticked", () => {
    expect(toggleField(["date", "name"], "grade", true)).toEqual(["date", "name", "grade"]);
  });
});

describe("effective header fields", () => {
  it("follows the document type until the sheet has its own list", () => {
    const prefs = defaultPrintPrefs();
    expect(effectiveHeaderFields([], "gyakorlo", prefs)).toEqual(["date", "total_points"]);
    expect(effectiveHeaderFields(["name"], "gyakorlo", prefs)).toEqual(["name"]);
    expect(effectiveHeaderFields([], "temazaro", prefs)).toContain("group");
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
