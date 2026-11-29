import { describe, expect, it } from "vitest";

import { modelText } from "./ai";
import { emptySource, kindFor, prepareSource, validateSource } from "./sources";

describe("source form", () => {
  it("derives the kind and generates a folded slug id", () => {
    const s = prepareSource({ ...emptySource(), title: "Sokszínű Matematika 11.", short_label: " Sokszínű 11. ", category: "feladatgyujtemeny", isbn: " " }, ["sokszinu-matematika-11"]);
    expect(s.id).toBe("sokszinu-matematika-11-2");
    expect(s.kind).toBe("textbook");
    expect(s.short_label).toBe("Sokszínű 11.");
    expect(s.isbn).toBeNull();
    expect(kindFor("egyeb")).toBe("own");
    expect(kindFor("erettsegi")).toBe("erettsegi");
  });
  it("requires exam data for Érettségi papers", () => {
    const e = validateSource({ ...emptySource(), title: "X", short_label: "X", category: "erettsegi", exam_year: 1850 });
    expect(e).toEqual({ exam_year: "year", exam_session: "required", exam_level: "required" });
    expect(validateSource({ ...emptySource(), category: "sajat" })).toEqual({ title: "required", short_label: "required" });
  });
  it("names models in Hungarian, never by raw id", () => {
    expect(modelText("gemini-4-carbon").desc).toBe("Legpontosabb (drágább) modell — csak fizetős kulccsal");
    expect(modelText("valami-uj-modell").name).not.toContain("valami");
  });
});
