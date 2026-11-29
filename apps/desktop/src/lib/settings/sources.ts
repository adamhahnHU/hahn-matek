/** Pure helpers for the Források / Könyvek form (unit-tested). */
import type { Source } from "../bindings/Source";
import type { SourceCategory } from "../bindings/SourceCategory";
import type { SourceKind } from "../bindings/SourceKind";
import { uniqueSlug } from "../bank/format";

export const SHORT_LABEL_MAX = 24;
export const CATEGORIES: SourceCategory[] = ["tankonyv", "feladatgyujtemeny", "erettsegi", "sajat", "egyeb"];

/** The coarse scope kind follows the teacher-facing category (ADR-005 Addendum A backfill rule). */
export function kindFor(category: SourceCategory): SourceKind {
  if (category === "tankonyv" || category === "feladatgyujtemeny") return "textbook";
  if (category === "erettsegi") return "erettsegi";
  return "own";
}

export function emptySource(): Source {
  return {
    id: "",
    title: "",
    short_label: "",
    category: "tankonyv",
    kind: "textbook",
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

export type SourceErrors = Partial<Record<"title" | "short_label" | "exam_year" | "exam_session" | "exam_level", "required" | "year">>;

export function validateSource(s: Source): SourceErrors {
  const e: SourceErrors = {};
  if (!s.title.trim()) e.title = "required";
  if (!s.short_label.trim()) e.short_label = "required";
  if (s.category === "erettsegi") {
    if (s.exam_year == null) e.exam_year = "required";
    else if (!Number.isInteger(s.exam_year) || s.exam_year < 1990 || s.exam_year > 2100) e.exam_year = "year";
    if (!s.exam_session) e.exam_session = "required";
    if (!s.exam_level) e.exam_level = "required";
  }
  return e;
}

const blank = (v: string | null) => (v && v.trim() ? v.trim() : null);

/** Normalize a form draft into the record sent to `save_source` (new id = accent-folded slug of the title). */
export function prepareSource(draft: Source, existingIds: string[]): Source {
  const exam = draft.category === "erettsegi";
  return {
    ...draft,
    id: draft.id || uniqueSlug(draft.title, existingIds),
    title: draft.title.trim(),
    short_label: draft.short_label.trim().slice(0, SHORT_LABEL_MAX),
    kind: kindFor(draft.category),
    authors: blank(draft.authors),
    edition_year: blank(draft.edition_year),
    isbn: blank(draft.isbn),
    exam_year: exam ? draft.exam_year : null,
    exam_session: exam ? draft.exam_session : null,
    exam_level: exam ? draft.exam_level : null,
  };
}
