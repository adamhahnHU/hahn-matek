import { describe, expect, it } from "vitest";

import { createDb, md, searchDb } from "../api/mock/bank";
import type { ProblemCard } from "../bindings/ProblemCard";
import type { Source } from "../bindings/Source";
import { activeFilters, buildQuery, clearAll, clearFilter, defaultFilters, toggleIn, withScope } from "./filters";
import { erettsegiBadge, foldAccents, slugify, sourceLine, uniqueSlug } from "./format";
import { examPaperRows } from "./rows";

const exam = (part: ProblemCard["exam_part"], number: number | null, points: number | null) => ({
  source: { id: "e", short_label: "Érettségi", kind: "erettsegi" as const, exam_year: 2011, exam_session: "majus" as const, exam_level: "kozep" as const },
  exam_part: part,
  exam_number: number,
  points,
});

describe("Érettségi badge", () => {
  it("formats the full badge", () => {
    expect(erettsegiBadge(exam("II/A.", 13, 12))).toBe("ÉRETTSÉGI • 2011. május • Közép • II/13 • 12 p");
    expect(erettsegiBadge(exam("I.", 3, 2))).toBe("ÉRETTSÉGI • 2011. május • Közép • I/3 • 2 p");
  });
  it("omits missing parts and ignores textbook problems", () => {
    expect(erettsegiBadge(exam(null, null, null))).toBe("ÉRETTSÉGI • 2011. május • Közép");
    const book = { source: { id: "b", short_label: "Sokszínű 10.", kind: "textbook" as const, exam_year: null, exam_session: null, exam_level: null }, exam_part: null, exam_number: null, points: 4 };
    expect(erettsegiBadge(book)).toBeNull();
    expect(sourceLine({ source: book.source, source_ref: "145/8" })).toBe("Sokszínű 10. • 145/8");
  });
});

describe("slugs with Hungarian folding", () => {
  it("folds every Hungarian accent", () => {
    expect(foldAccents("ÁRVÍZTŰRŐ TÜKÖRFÚRÓGÉP")).toBe("arvizturo tukorfurogep");
    expect(slugify("Sokszínű Matematika 10.")).toBe("sokszinu-matematika-10");
    expect(slugify("  Érettségi – 2011. május (közép)  ")).toBe("erettsegi-2011-majus-kozep");
  });
  it("keeps ids unique", () => {
    expect(uniqueSlug("Saját feladatok", ["sajat-feladatok", "sajat-feladatok-2"])).toBe("sajat-feladatok-3");
    expect(uniqueSlug("!!!", [])).toBe("forras");
  });
});

describe("query building", () => {
  it("maps filters and sorts multi-selects", () => {
    const q = buildQuery({ ...defaultFilters(), text: "  terfogat ", evfolyam: [12, 10], nehezseg: [3, 1], szint: "emelt" }, 200, 100);
    expect(q).toMatchObject({ text: "terfogat", scope: "all", evfolyam: [10, 12], nehezseg: [1, 3], szint: "emelt", offset: 200, limit: 100 });
    expect(q.exam_year).toBeNull();
  });
  it("applies only the filters visible in the current scope", () => {
    const f = { ...defaultFilters("erettsegi"), evfolyam: [9], szint: "emelt" as const, examYear: 2011, examPart: "I." as const };
    const q = buildQuery(f);
    expect(q.evfolyam).toEqual([]);
    expect(q.szint).toBeNull();
    expect(q.exam_year).toBe(2011);
    expect(activeFilters(f, []).map((a) => a.key)).toEqual(["examYear", "examPart"]);
    expect(buildQuery({ ...f, scope: "all" }).exam_year).toBeNull();
  });
  it("clears and toggles", () => {
    const f = { ...defaultFilters("library"), text: "x", evfolyam: [9, 10] };
    expect(clearFilter(f, "evfolyam").evfolyam).toEqual([]);
    expect(clearAll(f)).toEqual(defaultFilters("library"));
    expect(toggleIn([9, 11], 10)).toEqual([9, 10, 11]);
    expect(toggleIn([9, 10], 10)).toEqual([9]);
  });
  it("drops a source that leaves the scope", () => {
    const sources = [{ id: "e", kind: "erettsegi" }, { id: "b", kind: "textbook" }] as Source[];
    expect(withScope({ ...defaultFilters(), sourceId: "e" }, "library", sources).sourceId).toBeNull();
    expect(withScope({ ...defaultFilters(), sourceId: "b" }, "library", sources).sourceId).toBe("b");
  });
});

describe("exam-paper dividers", () => {
  it("inserts a divider before each part", () => {
    const rows = examPaperRows([{ exam_part: "I." }, { exam_part: "I." }, { exam_part: "II/A." }, { exam_part: "II/B." }, { exam_part: "II/B." }]);
    expect(rows.map((r) => (r.kind === "divider" ? r.part : r.index))).toEqual(["I.", 0, 1, "II/A.", 2, "II/B.", 3, 4]);
  });
  it("adds no divider for cards without a part", () => {
    expect(examPaperRows([{ exam_part: null }, undefined])).toEqual([
      { kind: "card", index: 0 },
      { kind: "card", index: 1 },
    ]);
  });
});

describe("mock search", () => {
  const db = createDb();
  const q = (over: Partial<ReturnType<typeof buildQuery>>) => searchDb(db, { ...buildQuery(defaultFilters()), ...over });

  it("has a realistic seed", () => {
    expect(q({}).total).toBe(37);
    expect(q({ scope: "erettsegi" }).total).toBe(8);
    expect(q({ scope: "library" }).total).toBe(29);
  });
  it("is accent-insensitive", () => {
    expect(q({ text: "masodfoku egyenlet" }).items.map((c) => c.id)).toContain(1007);
    expect(q({ text: "terfogat" }).total).toBeGreaterThan(0);
    expect(q({ text: "szogfuggveny" }).total).toBeGreaterThan(0);
  });
  it("orders one exam paper canonically", () => {
    const page = q({ scope: "erettsegi", exam_year: 2011, exam_session: "majus", exam_level: "kozep" });
    expect(page.ordering).toBe("exam_paper");
    expect(page.items.map((c) => c.exam_number)).toEqual([3, 7, 13, 16]);
    const bySource = q({ source_id: "erettsegi-2024-majus-kozep" });
    expect(bySource.ordering).toBe("exam_paper");
    const all = q({ scope: "erettsegi" });
    expect(all.ordering).toBe("exam_chronological");
    expect(all.items[0]!.source?.exam_year).toBe(2024);
  });
  it("filters and pages", () => {
    expect(q({ evfolyam: [9], nehezseg: [1] }).items.every((c) => c.evfolyam === 9 && c.nehezseg === 1)).toBe(true);
    const big = createDb(500);
    const page = searchDb(big, { ...buildQuery(defaultFilters()), offset: 100, limit: 100 });
    expect(page.total).toBe(537);
    expect(page.items).toHaveLength(100);
    expect(page.offset).toBe(100);
  });
  it("builds sub-part lists from the mock markdown", () => {
    const doc = md("Oldd meg!\na) $x = 1$\nb) $y = 2$") as unknown as { content: { type: string; attrs?: { type: string } }[] };
    expect(doc.content.map((n) => n.type)).toEqual(["paragraph", "orderedList"]);
    expect(doc.content[1]!.attrs!.type).toBe("a");
  });
});

describe("result set change", () => {
  it("collapses every unfolded card and its solution", async () => {
    const { bank } = await import("./store.svelte");
    bank.expanded.add(1);
    bank.expanded.add(2);
    bank.solutionOpen.add(1);
    bank.collapseAll();
    expect(bank.expanded.size).toBe(0);
    expect(bank.solutionOpen.size).toBe(0);
  });
});
