import { describe, expect, it } from "vitest";

import type { Problem } from "../bindings/Problem";
import type { SheetItem } from "../bindings/SheetItem";
import {
  addGroup,
  alignGroup,
  appendFigureRef,
  blankItem,
  exportFileName,
  figureRefs,
  groupLabel,
  isGenerated,
  newGroup,
  removeGroup,
  sourceIndex,
  tabAfterRemoval,
  huDate,
  insertAt,
  isDocEmpty,
  itemFromProblem,
  moveItem,
  moveToGap,
  parsePoints,
  sourceLabel,
  stepPoints,
  taskNumber,
  toStoredDoc,
  totalPoints,
} from "./sheet-logic";

function problem(over: Partial<Problem> = {}): Problem {
  return {
    id: 42,
    uuid: "u-42",
    evfolyam: 10,
    szint: "kozepszint",
    temakor_fo: "szamelmelet_algebra",
    temakor_al: "Másodfokú egyenletek",
    nehezseg: 2,
    tipus: "gyakorlo",
    source_id: "sokszinu-10",
    source: { id: "sokszinu-10", short_label: "Sokszínű 10.", kind: "textbook", exam_year: null, exam_session: null, exam_level: null },
    source_ref: "145/8",
    chapter_hint: null,
    ajanlott_pontszam: 6,
    exam_part: null,
    exam_number: null,
    official_points: null,
    cimkek: [],
    content_doc: { type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text: "Oldd meg!" }] }] },
    solution_doc: null,
    diagrams: [],
    plain_text: "Oldd meg!",
    created_at: "2026-11-01 10:00:00",
    updated_at: "2026-11-01 10:00:00",
    ...over,
  };
}

const item = (id: string, points: number | null = null, pair: string | null = null): SheetItem => ({
  ...blankItem(),
  id,
  points,
  pair_id: pair,
});

describe("numbering and points", () => {
  it("numbers tasks from their position", () => {
    expect([0, 1, 2].map(taskNumber)).toEqual(["1.", "2.", "3."]);
  });

  it("sums points, unset counts as zero", () => {
    expect(totalPoints([item("a", 6), item("b", null), item("c", 14)])).toBe(20);
    expect(totalPoints([])).toBe(0);
  });

  it("parses the points input leniently", () => {
    expect(parsePoints("6")).toBe(6);
    expect(parsePoints(" 12 pont")).toBe(12);
    expect(parsePoints("")).toBeNull();
    expect(parsePoints("-3")).toBeNull();
    expect(parsePoints("abc")).toBeNull();
    expect(parsePoints("150")).toBe(99);
    expect(stepPoints(null, 1)).toBe(1);
    expect(stepPoints(99, 1)).toBe(99);
    expect(stepPoints(0, -1)).toBe(0);
    expect(stepPoints(5, -1)).toBe(4);
  });
});

describe("reordering", () => {
  const list = ["a", "b", "c", "d"];

  it("moves up and down", () => {
    expect(moveItem(list, 2, 1)).toEqual(["a", "c", "b", "d"]);
    expect(moveItem(list, 0, 1)).toEqual(["b", "a", "c", "d"]);
    expect(moveItem(list, 3, 10)).toEqual(list);
    expect(list).toEqual(["a", "b", "c", "d"]);
  });

  it("moves to an insertion gap (drag and drop)", () => {
    expect(moveToGap(list, 0, 4)).toEqual(["b", "c", "d", "a"]);
    expect(moveToGap(list, 3, 0)).toEqual(["d", "a", "b", "c"]);
    expect(moveToGap(list, 1, 2)).toEqual(list);
    expect(moveToGap(list, 1, 1)).toEqual(list);
  });

  it("inserts at a gap", () => {
    expect(insertAt(list, 2, ["x", "y"])).toEqual(["a", "b", "x", "y", "c", "d"]);
    expect(insertAt(list, 99, ["x"])).toEqual([...list, "x"]);
  });

  it("aligns a generated version to its source order, orphans last", () => {
    const a = [item("a1"), item("a2"), item("a3")];
    const b = [item("b3", null, "a3"), item("bx", null, "gone"), item("b1", null, "a1")];
    expect(alignGroup(a, b).map((x) => x.id)).toEqual(["b1", "b3", "bx"]);
  });
});

describe("bank snapshot", () => {
  it("formats textbook and érettségi source labels", () => {
    expect(sourceLabel(problem())).toBe("Sokszínű 10. • 145/8");
    expect(
      sourceLabel(
        problem({
          source: { id: "e", short_label: "Érettségi 2011 máj.", kind: "erettsegi", exam_year: 2011, exam_session: "majus", exam_level: "kozep" },
          source_ref: null,
          exam_part: "I.",
          exam_number: 3,
        }),
      ),
    ).toBe("Érettségi 2011. május • I/3");
    expect(
      sourceLabel(
        problem({
          source: { id: "e", short_label: "x", kind: "erettsegi", exam_year: 2019, exam_session: "oktober", exam_level: "emelt" },
          exam_part: "II/B.",
          exam_number: 13,
        }),
      ),
    ).toBe("Emelt érettségi 2019. október • II/B/13");
    expect(sourceLabel(problem({ source: null, source_ref: null }))).toBeNull();
  });

  it("copies the problem (official points win)", () => {
    const p = problem({ official_points: 12 });
    const it = itemFromProblem(p);
    expect(it.origin_problem_id).toBe(42);
    expect(it.points).toBe(12);
    expect(it.meta.source_label).toBe("Sokszínű 10. • 145/8");
    expect(it.content_doc).toEqual(p.content_doc);
    expect(it.content_doc).not.toBe(p.content_doc);
    expect(itemFromProblem(problem()).points).toBe(6);
    expect(itemFromProblem(problem({ ajanlott_pontszam: null })).points).toBeNull();
  });
});

describe("documents", () => {
  it("detects empty documents", () => {
    expect(isDocEmpty(blankItem().content_doc)).toBe(true);
    expect(isDocEmpty(problem().content_doc)).toBe(false);
    expect(isDocEmpty({ type: "doc", content: [{ type: "paragraph", content: [{ type: "mathInline", attrs: { latex: "x" } }] }] })).toBe(false);
  });

  it("stores ordered lists with an explicit Hungarian style", () => {
    const doc = toStoredDoc({
      type: "doc",
      content: [
        { type: "orderedList", attrs: { start: 1, type: null }, content: [] },
        { type: "orderedList", attrs: { start: 2, type: "1" }, content: [] },
        { type: "figure", attrs: { ref: "f1", widthMm: null } },
      ],
    });
    expect(doc).toEqual({
      type: "doc",
      content: [
        { type: "orderedList", attrs: { start: 1, type: "a" }, content: [] },
        { type: "orderedList", attrs: { start: 2, type: "1" }, content: [] },
        { type: "figure", attrs: { ref: "f1" } },
      ],
    });
  });

  it("preserves non-default figure align and strips default table cell attrs", () => {
    const doc = toStoredDoc({
      type: "doc",
      content: [
        { type: "figure", attrs: { ref: "f1", widthMm: 60, align: "right" } },
        { type: "figure", attrs: { ref: "f2", widthMm: null, align: "center" } },
        {
          type: "table",
          content: [
            {
              type: "tableRow",
              content: [
                { type: "tableHeader", attrs: { colspan: 1, rowspan: 1, colwidth: null }, content: [{ type: "paragraph", content: [{ type: "text", text: "x" }] }] },
                { type: "tableCell", attrs: { colspan: 2, rowspan: 1, colwidth: null }, content: [{ type: "paragraph", content: [{ type: "text", text: "y" }] }] },
              ],
            },
          ],
        },
      ],
    });
    expect(doc).toEqual({
      type: "doc",
      content: [
        { type: "figure", attrs: { ref: "f1", widthMm: 60, align: "right" } },
        { type: "figure", attrs: { ref: "f2" } },
        {
          type: "table",
          content: [
            {
              type: "tableRow",
              content: [
                { type: "tableHeader", content: [{ type: "paragraph", content: [{ type: "text", text: "x" }] }] },
                { type: "tableCell", attrs: { colspan: 2 }, content: [{ type: "paragraph", content: [{ type: "text", text: "y" }] }] },
              ],
            },
          ],
        },
      ],
    });
  });

  it("appends figure references and finds them again", () => {
    const d = appendFigureRef(problem().content_doc, "fig-1");
    expect(figureRefs(d)).toEqual(["fig-1"]);
    expect(figureRefs(appendFigureRef(d, "fig-2"))).toEqual(["fig-1", "fig-2"]);
  });
});

describe("Hungarian formatting", () => {
  it("formats dates the Hungarian way", () => {
    expect(huDate(new Date(2026, 10, 28))).toBe("2026. november 28.");
    expect(huDate("2026-03-05 08:00:00")).toBe("2026. március 5.");
    expect(huDate("nonsense")).toBe("");
    expect(huDate(null)).toBe("");
  });

  it("builds friendly file names without accents", () => {
    expect(exportFileName("10.B – Másodfokú egyenletek TZ", "temazaro", { group: 0, solutions: false }, "pdf", 2)).toBe("10_B_Masodfoku_egyenletek_TZ_A.pdf");
    expect(exportFileName("", "gyakorlo", { group: 1, solutions: true }, "docx", 2)).toBe("feladatsor_megoldas_B.docx");
  });
});

describe("versions", () => {
  it("labels versions by position, none for a single one", () => {
    expect(groupLabel(0, 1)).toBeNull();
    expect([0, 1, 2].map((i) => groupLabel(i, 3))).toEqual(["A", "B", "C"]);
    expect(groupLabel(26, 30)).toBe("AA");
  });

  it("names a single-version file without a letter", () => {
    expect(exportFileName("Dolgozat", "temazaro", { group: 0, solutions: false }, "pdf")).toBe("Dolgozat.pdf");
    expect(exportFileName("Dolgozat", "temazaro", { group: 0, solutions: true }, "pdf")).toBe("Dolgozat_megoldas.pdf");
  });

  it("adds a version at the end and reports its position", () => {
    const first = newGroup();
    const r = addGroup([first], newGroup([item("x")], first.id));
    expect(r.index).toBe(1);
    expect(r.groups).toHaveLength(2);
    expect(isGenerated(r.groups, 1)).toBe(true);
    expect(isGenerated(r.groups, 0)).toBe(false);
    expect(sourceIndex(r.groups, 1)).toBe(0);
  });

  it("removes a version, frees the versions generated from it and never removes the last one", () => {
    const a = newGroup();
    const b = newGroup([], a.id);
    const c = newGroup([], b.id);
    const left = removeGroup([a, b, c], 1);
    expect(left.map((g) => g.id)).toEqual([a.id, c.id]);
    expect(left[1]!.generated_from).toBeNull();
    expect(isGenerated(left, 1)).toBe(false);
    expect(removeGroup([a], 0)).toHaveLength(1);
    expect(removeGroup([a, b], 5)).toHaveLength(2);
  });

  it("treats a version whose source vanished as independent", () => {
    const g = newGroup([], "gone");
    expect(isGenerated([newGroup(), g], 1)).toBe(false);
  });

  it("shows the neighbouring tab after a removal", () => {
    expect(tabAfterRemoval(0, 2)).toBe(0);
    expect(tabAfterRemoval(2, 2)).toBe(1);
    expect(tabAfterRemoval(1, 3)).toBe(1);
  });
});

describe("figure captions and rows (ADR-028)", () => {
  const row = {
    type: "doc",
    content: [
      { type: "figure", attrs: { ref: "f0", widthMm: null, align: "center" }, content: [{ type: "text", text: "1. ábra" }] },
      {
        type: "figureRow",
        attrs: { gapMm: null },
        content: [
          { type: "figureRowItem", attrs: { ref: "a" }, content: [{ type: "text", text: "A" }] },
          { type: "figureRowItem", attrs: { ref: "b" } },
        ],
      },
    ],
  } as never;

  it("collects the refs of figures and row items in document order", () => {
    expect(figureRefs(row)).toEqual(["f0", "a", "b"]);
  });

  it("a row is content, so the document is not empty", () => {
    expect(isDocEmpty({ type: "doc", content: [{ type: "figureRow", content: [] }] } as never)).toBe(false);
  });

  it("stores rows and captions in the stored vocabulary", () => {
    const out = toStoredDoc(row) as unknown as { content: { type: string; attrs?: unknown; content?: unknown[] }[] };
    expect(out.content[0]?.attrs).toEqual({ ref: "f0" });
    expect(out.content[0]?.content).toHaveLength(1);
    expect(out.content[1]?.attrs).toBeUndefined();
    expect(out.content[1]?.content).toHaveLength(2);
  });
});
