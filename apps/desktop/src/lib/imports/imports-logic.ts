/** Pure logic of the Importálás dialog: duplicate-choice flow and Word staging (unit-tested). */
import type { DuplicateMatch } from "../bindings/DuplicateMatch";
import type { DuplicatePolicy } from "../bindings/DuplicatePolicy";
import type { ExamRef } from "../bindings/ExamRef";
import type { Figure } from "../bindings/Figure";
import type { FigureHint } from "../bindings/FigureHint";
import type { PackPreview } from "../bindings/PackPreview";
import type { ProblemInput } from "../bindings/ProblemInput";
import type { Source } from "../bindings/Source";
import type { StagedProblem } from "../bindings/StagedProblem";
import type { TemakorFo } from "../bindings/TemakorFo";
import type { TopicPathPreview } from "../bindings/TopicPathPreview";
import type { WordImportResult } from "../bindings/WordImportResult";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import { emptyDoc, plain } from "../editor/sheet-logic";

export const DUPLICATE_POLICIES: DuplicatePolicy[] = [
  "skip",
  "update",
  "keep_both",
];

/** The choice is only offered when something already exists — or when we cannot know (no preview, browser upload). */
export function needsDuplicateChoice(preview: PackPreview | null): boolean {
  return preview === null || preview.duplicate_count > 0;
}

/** Without duplicates the policy is irrelevant and stays the safe default („Kihagyás”). */
export function effectivePolicy(
  preview: PackPreview | null,
  chosen: DuplicatePolicy,
): DuplicatePolicy {
  return needsDuplicateChoice(preview) ? chosen : "skip";
}

/** Anything to load at all? (A preview with zero new problems and a „Kihagyás” policy would do nothing.) */
export function packHasWork(
  preview: PackPreview,
  policy: DuplicatePolicy,
): boolean {
  return (
    preview.new_count > 0 || (preview.duplicate_count > 0 && policy !== "skip")
  );
}

/** 0–100 for the progress bar. */
export function progressPercent(done: number, total: number): number {
  return total > 0
    ? Math.min(100, Math.max(0, Math.round((done / total) * 100)))
    : 0;
}

// ---------------------------------------------------------------------------------------------------------------
// Word staging

export interface StagedRow {
  key: number;
  include: boolean;
  label: string;
  points: number | null;
  content_doc: JsonValue;
  solution_doc: JsonValue | null;
  diagrams: Figure[];
  warnings_hu: string[];
  /** What the automatic (AI) review changed on this problem (ADR-029). */
  review_hu: string[];
  /** Figures the review thinks the program could redraw (advisory only). */
  figure_hints: FigureHint[];
  status: "pending" | "saved" | "failed";
  /** The érettségi paper a coded label (`3/050528/7.)`) cites, with candidates (ADR-024 §2). */
  exam_ref: ExamRef | null;
  /** Chosen paper id; `""` = the teacher said it is not an érettségi problem; `null` = not decided (ambiguous). */
  paper: string | null;
  /** Bank problems this one duplicates, strongest first (ADR-024 §5); filled in after staging. */
  dupes: DuplicateMatch[];
  /** Where the file's own structure puts it (file topic, then section headings), below the NAT branch (ADR-025). */
  topic_path: string[];
  /** Topic chosen by hand in the review ("Másik témakör…"); only valid for `topic_branch`. */
  topic_ids: number[] | null;
  topic_branch: TemakorFo | null;
}

/** Cache key of a heading path. */
export const pathKey = (path: readonly string[]): string => path.join("\u001f");

/** Display segments of where a staged problem lands: below the branch root, new topics marked. */
export function topicSegments(preview: TopicPathPreview | null | undefined): { name: string; isNew: boolean }[] {
  if (!preview) return [];
  const created = preview.steps.filter((s) => s !== "existing").length;
  const below = preview.path.slice(1);
  return below.map((name, i) => ({ name, isNew: i >= below.length - created }));
}

/** More than one plausible paper (mirrors `ExamRef::needs_confirmation`): the teacher must choose. */
export function examAmbiguous(r: ExamRef): boolean {
  const [first, second] = r.candidates;
  return !!first && !!second && second.confidence * 2 >= first.confidence;
}

/** The paper picked automatically: the best candidate unless the code is ambiguous. */
export function initialPaper(r: ExamRef | null | undefined): string | null {
  if (!r || examAmbiguous(r)) return null;
  return r.candidates[0]?.paper.id ?? null;
}

export function rowsFromResult(r: WordImportResult): StagedRow[] {
  return r.problems.map((p: StagedProblem, key) => ({
    key,
    include: true,
    label: p.label,
    points: p.points,
    content_doc: plain<JsonValue>(p.content_doc ?? emptyDoc()),
    solution_doc:
      p.solution_doc == null ? null : plain<JsonValue>(p.solution_doc),
    diagrams: plain<Figure[]>(p.diagrams),
    warnings_hu: [...p.warnings_hu],
    review_hu: [...(p.review_hu ?? [])],
    figure_hints: plain<FigureHint[]>(p.figure_hints ?? []),
    status: "pending",
    exam_ref: p.exam_ref ?? null,
    paper: initialPaper(p.exam_ref),
    dupes: [],
    topic_path: [...(p.topic_path ?? [])],
    topic_ids: null,
    topic_branch: null,
  }));
}

export const selectedRows = (rows: readonly StagedRow[]): StagedRow[] =>
  rows.filter((r) => r.include && r.status !== "saved");

export const setAll = (
  rows: readonly StagedRow[],
  include: boolean,
): StagedRow[] =>
  rows.map((r) => (r.status === "saved" ? r : { ...r, include }));

export interface StagingDefaults {
  source_id: string | null;
  evfolyam: number;
  temakor_fo: TemakorFo;
  /** Shown as the source reference on the card, e.g. the file name. */
  fileName: string;
}

export function inputFromStaged(
  row: StagedRow,
  d: StagingDefaults,
): ProblemInput {
  return {
    id: null,
    evfolyam: d.evfolyam,
    szint: "kozepszint",
    temakor_fo: d.temakor_fo,
    temakor_al: null,
    nehezseg: 2,
    tipus: "temazaro",
    source_id: d.source_id,
    source_ref: row.exam_ref?.raw ?? (row.label.trim() || null),
    chapter_hint: null,
    ajanlott_pontszam: row.points,
    exam_part: null,
    exam_number: row.exam_ref && row.paper ? row.exam_ref.number : null,
    official_points: null,
    ...(row.exam_ref && row.paper ? { exam_paper: row.paper } : {}),
    cimkek: [],
    content_doc: plain<JsonValue>(row.content_doc),
    solution_doc:
      row.solution_doc == null ? null : plain<JsonValue>(row.solution_doc),
    diagrams: plain<Figure[]>(row.diagrams),
    ...(row.topic_ids?.length && row.topic_branch === d.temakor_fo
      ? { topic_ids: [...row.topic_ids] }
      : row.topic_path.length
        ? { topic_path: [...row.topic_path] }
        : {}),
  };
}

/** The school year the file's folder names (`9.évfolyam`), when every problem agrees. */
export function gradeHint(r: WordImportResult): number | null {
  const hints = new Set(r.problems.map((p) => p.grade_hint ?? null));
  const [only] = [...hints];
  return hints.size === 1 && only != null ? only : null;
}

/** The suggested home of imported old tests; created on approval when the teacher has no such source yet. */
export const DEFAULT_SOURCE_ID = "sajat-regi-dolgozatok";

export function defaultSource(title: string, shortLabel: string): Source {
  return {
    id: DEFAULT_SOURCE_ID,
    title,
    short_label: shortLabel,
    category: "sajat",
    kind: "own",
    authors: null,
    grade_hint: null,
    edition_year: null,
    isbn: null,
    exam_year: null,
    exam_session: null,
    exam_level: null,
    problem_count: 0,
  };
}

export const sourceExists = (
  sources: readonly Source[],
  id: string | null,
): boolean => !!id && sources.some((s) => s.id === id);
