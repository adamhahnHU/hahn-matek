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
  gradeHint,
  topicSegments,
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
        review_hu: ["Ezt a feladatot 2 szétszakadt részből vontuk össze."],
        figure_hints: [{ figure_id: "f1", native_kind: "number_line" }],
      },
    ],
  };

  it("carries the automatic review's notes and figure hints onto the rows", () => {
    const rows = rowsFromResult(result);
    expect(rows[0]!.review_hu).toEqual([]);
    expect(rows[0]!.figure_hints).toEqual([]);
    expect(rows[1]!.review_hu).toEqual(["Ezt a feladatot 2 szétszakadt részből vontuk össze."]);
    expect(rows[1]!.figure_hints[0]!.native_kind).toBe("number_line");
  });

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

describe("topic paths in the import review (ADR-025)", () => {
  const staged = (topic_path: string[], grade_hint?: number) => ({
    label: "1.",
    content_doc: { type: "doc", content: [] },
    solution_doc: null,
    diagrams: [],
    points: null,
    warnings_hu: [],
    topic_path,
    ...(grade_hint ? { grade_hint } : {}),
  });
  const opts = { source_id: null, evfolyam: 9, temakor_fo: "gondolkodasi_modszerek" as const, fileName: "x.docx" };

  it("passes the heading path on, unless the teacher picked a topic for the same branch", () => {
    const row = rowsFromResult({ file_name: "x.docx", warnings_hu: [], problems: [staged(["Halmazok", "Intervallumok"])] })[0]!;
    expect(inputFromStaged(row, opts)).toMatchObject({ topic_path: ["Halmazok", "Intervallumok"] });
    expect(inputFromStaged(row, opts)).not.toHaveProperty("topic_ids");
    const picked = { ...row, topic_ids: [7], topic_branch: "gondolkodasi_modszerek" as const };
    expect(inputFromStaged(picked, opts)).toMatchObject({ topic_ids: [7] });
    expect(inputFromStaged(picked, opts)).not.toHaveProperty("topic_path");
    // A pick made under another branch no longer applies.
    expect(inputFromStaged({ ...picked, topic_branch: "geometria" }, opts)).toMatchObject({
      topic_path: ["Halmazok", "Intervallumok"],
    });
    const none = rowsFromResult({ file_name: "x.docx", warnings_hu: [], problems: [staged([])] })[0]!;
    expect(inputFromStaged(none, opts)).not.toHaveProperty("topic_path");
  });

  it("marks the topics that the save will create", () => {
    expect(
      topicSegments({
        path: ["Gondolkodási módszerek", "Venn-ábrák", "Logikai szita"],
        node_id: null,
        steps: ["synonym"],
      }),
    ).toEqual([
      { name: "Venn-ábrák", isNew: false },
      { name: "Logikai szita", isNew: true },
    ]);
    expect(topicSegments({ path: ["Geometria", "Hasonlóság"], node_id: 3, steps: ["existing"] })).toEqual([
      { name: "Hasonlóság", isNew: false },
    ]);
    expect(topicSegments(null)).toEqual([]);
  });

  it("takes the school year from the folder only when every problem agrees", () => {
    const r = (a?: number, b?: number) => ({ file_name: "x.docx", warnings_hu: [], problems: [staged([], a), staged([], b)] });
    expect(gradeHint(r(9, 9))).toBe(9);
    expect(gradeHint(r(9, 10))).toBeNull();
    expect(gradeHint(r())).toBeNull();
  });
});
