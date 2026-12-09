import { describe, expect, it } from "vitest";

import type { PackPreview } from "../bindings/PackPreview";
import type { ExamRef } from "../bindings/ExamRef";
import type { Paper } from "../bindings/Paper";
import type { WordImportResult } from "../bindings/WordImportResult";
import {
  defaultSource,
  DEFAULT_SOURCE_ID,
  effectivePolicy,
  examAmbiguous,
  initialPaper,
  inputFromStaged,
  needsDuplicateChoice,
  packHasWork,
  progressPercent,
  rowsFromResult,
  selectedRows,
  setAll,
  sourceExists,
} from "./imports-logic";

const preview = (over: Partial<PackPreview> = {}): PackPreview => ({
  pack_id: "p",
  source_title: "Könyv",
  source_is_new: true,
  problem_count: 10,
  new_count: 8,
  duplicate_count: 2,
  invalid: [],
  ...over,
});

describe("pack duplicate-choice flow", () => {
  it("offers the choice only when duplicates exist, or when no preview is available", () => {
    expect(needsDuplicateChoice(preview())).toBe(true);
    expect(
      needsDuplicateChoice(preview({ duplicate_count: 0, new_count: 10 })),
    ).toBe(false);
    expect(needsDuplicateChoice(null)).toBe(true);
  });

  it("falls back to Kihagyás when there is nothing to choose", () => {
    expect(effectivePolicy(preview({ duplicate_count: 0 }), "update")).toBe(
      "skip",
    );
    expect(effectivePolicy(preview(), "update")).toBe("update");
    expect(effectivePolicy(preview(), "keep_both")).toBe("keep_both");
  });

  it("recognizes a pack that would change nothing", () => {
    const allDup = preview({ new_count: 0, duplicate_count: 10 });
    expect(packHasWork(allDup, "skip")).toBe(false);
    expect(packHasWork(allDup, "update")).toBe(true);
    expect(packHasWork(preview(), "skip")).toBe(true);
  });

  it("clamps the progress bar", () => {
    expect(progressPercent(50, 200)).toBe(25);
    expect(progressPercent(5, 0)).toBe(0);
    expect(progressPercent(300, 200)).toBe(100);
  });
});

describe("Word staging", () => {
  const result: WordImportResult = {
    file_name: "dolgozat.docx",
    warnings_hu: [],
    problems: [
      {
        label: "1.",
        content_doc: { type: "doc", content: [] },
        solution_doc: null,
        diagrams: [],
        points: 4,
        warnings_hu: [],
      },
      {
        label: "2.",
        content_doc: { type: "doc", content: [] },
        solution_doc: null,
        diagrams: [],
        points: null,
        warnings_hu: ["Ellenőrizd."],
      },
    ],
  };

  it("stages every problem selected; select all / none works and saved rows stay out", () => {
    let rows = rowsFromResult(result);
    expect(selectedRows(rows)).toHaveLength(2);
    rows = setAll(rows, false);
    expect(selectedRows(rows)).toHaveLength(0);
    rows = setAll(rows, true).map((r, i) =>
      i === 0 ? { ...r, status: "saved" as const } : r,
    );
    expect(selectedRows(rows).map((r) => r.label)).toEqual(["2."]);
    expect(setAll(rows, false)[0]!.status).toBe("saved");
  });

  it("builds problem inputs with the chosen defaults, label and points", () => {
    const row = rowsFromResult(result)[0]!;
    const input = inputFromStaged(row, {
      source_id: DEFAULT_SOURCE_ID,
      evfolyam: 11,
      temakor_fo: "geometria",
      fileName: "dolgozat.docx",
    });
    expect(input).toMatchObject({
      id: null,
      evfolyam: 11,
      temakor_fo: "geometria",
      source_id: DEFAULT_SOURCE_ID,
      source_ref: "1.",
      ajanlott_pontszam: 4,
      tipus: "temazaro",
    });
  });

  it("the suggested source is an own source and is created only when missing", () => {
    const s = defaultSource("Saját régi dolgozatok", "Régi dolgozatok");
    expect(s).toMatchObject({
      id: DEFAULT_SOURCE_ID,
      kind: "own",
      category: "sajat",
    });
    expect(sourceExists([s], DEFAULT_SOURCE_ID)).toBe(true);
    expect(sourceExists([], DEFAULT_SOURCE_ID)).toBe(false);
    expect(sourceExists([s], null)).toBe(false);
  });
});

describe("coded labels (érettségi papers)", () => {
  const paper = (id: string): Paper => ({
    id,
    title: id,
    year: 2005,
    session: "majus",
    level: "kozep",
    variant: "fo",
    variant_no: null,
    date: null,
    problems: null,
  });
  const ref = (...conf: number[]): ExamRef => ({
    raw: "3/0505/7.)",
    code: "0505",
    number: 7,
    candidates: conf.map((c, i) => ({
      paper: paper(`p${i}`),
      confidence: c,
      listed: true,
    })),
  });
  const result = (r: ExamRef): WordImportResult => ({
    file_name: "gyujtemeny.docx",
    warnings_hu: [],
    problems: [
      {
        label: "3.",
        content_doc: { type: "doc", content: [] },
        solution_doc: null,
        diagrams: [],
        points: null,
        warnings_hu: [],
        exam_ref: r,
      },
    ],
  });
  const opts = {
    source_id: DEFAULT_SOURCE_ID,
    evfolyam: 12,
    temakor_fo: "geometria" as const,
    fileName: "gyujtemeny.docx",
  } as const;

  it("a clear best candidate is picked; a close second asks the teacher", () => {
    expect(examAmbiguous(ref(95))).toBe(false);
    expect(examAmbiguous(ref(95, 20))).toBe(false);
    expect(examAmbiguous(ref(60, 30))).toBe(true);
    expect(initialPaper(ref(95, 20))).toBe("p0");
    expect(initialPaper(ref(60, 55))).toBeNull();
    expect(initialPaper(ref())).toBeNull();
    expect(initialPaper(null)).toBeNull();
  });

  it("keeps the code as written and links the paper and number only when a paper is chosen", () => {
    const linked = inputFromStaged(rowsFromResult(result(ref(95)))[0]!, opts);
    expect(linked).toMatchObject({
      source_ref: "3/0505/7.)",
      exam_number: 7,
      exam_paper: "p0",
    });
    const undecided = inputFromStaged(
      rowsFromResult(result(ref(60, 55)))[0]!,
      opts,
    );
    expect(undecided).toMatchObject({
      source_ref: "3/0505/7.)",
      exam_number: null,
    });
    expect(undecided.exam_paper).toBeUndefined();
  });
});
