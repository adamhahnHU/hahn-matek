/** Feladatbank filter state → `SearchQuery` and the active-filter summary (pure, unit-tested). */
import type { ExamLevel } from "../bindings/ExamLevel";
import type { ExamPart } from "../bindings/ExamPart";
import type { ExamSession } from "../bindings/ExamSession";
import type { Scope } from "../bindings/Scope";
import type { SearchQuery } from "../bindings/SearchQuery";
import type { Source } from "../bindings/Source";
import type { Szint } from "../bindings/Szint";
import type { TemakorFo } from "../bindings/TemakorFo";
import { hu } from "../i18n/hu";
import { examDate } from "./format";

export const PAGE_SIZE = 100;
export const GRADES = [9, 10, 11, 12] as const;
export const DIFFICULTIES = [1, 2, 3, 4, 5] as const;
export const LEVELS: Szint[] = ["kozepszint", "emelt"];
export const BRANCHES: TemakorFo[] = [
  "gondolkodasi_modszerek",
  "szamelmelet_algebra",
  "fuggvenyek_analizis",
  "geometria",
  "valoszinuseg_statisztika",
];
export const EXAM_SESSIONS: ExamSession[] = ["majus", "oktober", "februar"];
export const EXAM_LEVELS: ExamLevel[] = ["kozep", "emelt"];
export const EXAM_PARTS: ExamPart[] = ["I.", "II/A.", "II/B."];

export interface FilterState {
  scope: Scope;
  text: string;
  evfolyam: number[];
  szint: Szint | null;
  temakor: TemakorFo | null;
  /** Topic tree node (ADR-025); its subtree matches. */
  topicId: number | null;
  nehezseg: number[];
  sourceId: string | null;
  tag: string | null;
  examYear: number | null;
  examSession: ExamSession | null;
  examLevel: ExamLevel | null;
  examPart: ExamPart | null;
}

export function defaultFilters(scope: Scope = "all"): FilterState {
  return {
    scope,
    text: "",
    evfolyam: [],
    szint: null,
    temakor: null,
    topicId: null,
    nehezseg: [],
    sourceId: null,
    tag: null,
    examYear: null,
    examSession: null,
    examLevel: null,
    examPart: null,
  };
}

/** Whether a source may be chosen in the given scope (keeps the Könyv / Forrás list consistent with the switcher). */
export function sourceInScope(source: Pick<Source, "kind">, scope: Scope): boolean {
  if (scope === "erettsegi") return source.kind === "erettsegi";
  if (scope === "library") return source.kind !== "erettsegi";
  return true;
}

/**
 * The query the backend receives. Filters hidden in the current scope never apply:
 * the Érettségi scope uses Év / Időszak / Szint / Rész instead of Évfolyam / Szint / Nehézség.
 */
export function buildQuery(f: FilterState, offset = 0, limit = PAGE_SIZE): SearchQuery {
  const exam = f.scope === "erettsegi";
  const text = f.text.trim();
  return {
    text: text === "" ? null : text,
    scope: f.scope,
    evfolyam: exam ? [] : [...f.evfolyam].sort((a, b) => a - b),
    szint: exam ? null : f.szint,
    temakor_fo: f.temakor,
    nehezseg: exam ? [] : [...f.nehezseg].sort((a, b) => a - b),
    source_id: f.sourceId,
    tag: f.tag,
    exam_year: exam ? f.examYear : null,
    exam_session: exam ? f.examSession : null,
    exam_level: exam ? f.examLevel : null,
    exam_part: exam ? f.examPart : null,
    ...(f.topicId != null ? { topic_id: f.topicId } : {}),
    offset,
    limit,
  };
}

/** Keys of `FilterState` that a summary chip can clear. */
export type FilterKey = Exclude<keyof FilterState, "scope">;

export interface ActiveFilter {
  key: FilterKey;
  label: string;
}

/** Human summary of the filters that actually apply (same rules as `buildQuery`). */
/** `topicLabel`: display path of the selected topic (the tree is not known here). */
export function activeFilters(f: FilterState, sources: Source[], topicLabel?: string): ActiveFilter[] {
  const q = buildQuery(f);
  const out: ActiveFilter[] = [];
  const b = hu.bank;
  if (q.text) out.push({ key: "text", label: b.filters.searchChip(q.text) });
  if (q.evfolyam.length) out.push({ key: "evfolyam", label: `${b.filters.grade}: ${q.evfolyam.map((g) => `${g}.`).join(", ")}` });
  if (q.szint) out.push({ key: "szint", label: b.levels[q.szint] });
  if (q.temakor_fo) out.push({ key: "temakor", label: b.branchShort[q.temakor_fo] });
  if (q.topic_id != null) out.push({ key: "topicId", label: hu.topics.filter.chip(topicLabel ?? hu.topics.filter.heading) });
  if (q.nehezseg.length) out.push({ key: "nehezseg", label: `${b.filters.difficulty}: ${q.nehezseg.join(", ")}` });
  if (q.source_id) {
    const s = sources.find((x) => x.id === q.source_id);
    out.push({ key: "sourceId", label: s?.short_label ?? b.filters.source });
  }
  if (q.tag) out.push({ key: "tag", label: b.filters.tagChip(q.tag) });
  if (q.exam_year != null) out.push({ key: "examYear", label: b.exam.yearOption(q.exam_year) });
  if (q.exam_session) out.push({ key: "examSession", label: b.exam.sessions[q.exam_session] });
  if (q.exam_level) out.push({ key: "examLevel", label: b.exam.levels[q.exam_level] });
  if (q.exam_part) out.push({ key: "examPart", label: b.exam.partDivider(q.exam_part) });
  return out;
}

/** Reset one filter to its default value (keeps scope). */
export function clearFilter(f: FilterState, key: FilterKey): FilterState {
  const d = defaultFilters(f.scope);
  return { ...f, [key]: d[key] };
}

/** Reset every filter except the scope (and optionally the search text). */
export function clearAll(f: FilterState, keepText = false): FilterState {
  return { ...defaultFilters(f.scope), text: keepText ? f.text : "" };
}

/** Toggle a value in a multi-select chip group (empty list = "MIND"). */
export function toggleIn(list: number[], value: number): number[] {
  return list.includes(value) ? list.filter((v) => v !== value) : [...list, value].sort((a, b) => a - b);
}

/** Switch scope, dropping a selected source that does not belong to the new scope. */
export function withScope(f: FilterState, scope: Scope, sources: Source[]): FilterState {
  const src = f.sourceId ? sources.find((s) => s.id === f.sourceId) : undefined;
  return { ...f, scope, sourceId: src && sourceInScope(src, scope) ? f.sourceId : null };
}

/** Heading for an exam paper, e.g. "2011. május — Középszint". */
export function paperTitle(source: Pick<Source, "exam_year" | "exam_session" | "exam_level" | "title">): string {
  const date = examDate(source);
  if (!date) return source.title;
  return source.exam_level ? `${date} — ${hu.bank.exam.levels[source.exam_level]}` : date;
}
