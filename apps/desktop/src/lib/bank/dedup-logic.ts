/** Pure helpers for the duplicate review (ADR-024 §3–5); copy comes from `hu.dedup`. */
import type { DuplicateMatch } from "../bindings/DuplicateMatch";
import type { DuplicatePair } from "../bindings/DuplicatePair";
import type { MergePreview } from "../bindings/MergePreview";
import type { MergeRequest } from "../bindings/MergeRequest";
import type { Problem } from "../bindings/Problem";
import { hu } from "../i18n/hu";

/** What the teacher ticked to carry over. */
export interface Carry {
  tags: boolean;
  chapter: boolean;
  figures: boolean;
}

export const ALL_CARRY: Carry = { tags: true, chapter: true, figures: true };

/** The pairs still worth showing: a problem merged away during this review is gone from every later pair. */
export function openPairs(
  pairs: readonly DuplicatePair[],
  gone: ReadonlySet<number>,
): DuplicatePair[] {
  return pairs.filter((p) => !gone.has(p.keep_id) && !gone.has(p.other_id));
}

/** Whether the preview carries anything over at all. */
export const carriesAnything = (p: MergePreview): boolean =>
  p.tags.length > 0 || p.chapter_hint != null || p.figures > 0;

export function mergeRequest(
  p: MergePreview,
  carry: Carry,
  subsetPart: string | null = null,
): MergeRequest {
  return {
    canonical_id: p.keep_id,
    merged_id: p.other_id,
    absorb_tags: carry.tags && p.tags.length > 0,
    absorb_chapter_hint: carry.chapter && p.chapter_hint != null,
    absorb_figures: carry.figures && p.figures > 0,
    ...(subsetPart ? { subset_part: subsetPart } : {}),
  };
}

/** Short solution status of one version. */
export function solutionLabel(
  p: Pick<Problem, "scoring_guide" | "solution_origin" | "solution_doc">,
): string {
  if (p.scoring_guide || p.solution_origin === "official")
    return hu.dedup.officialSolution;
  return p.solution_doc ? hu.dedup.hasSolution : hu.dedup.noSolution;
}

/** The staging hint for an imported problem that is already in the bank, if any (strongest match). */
export function stagedDuplicateText(
  matches: readonly DuplicateMatch[],
): string | null {
  const m = matches[0];
  if (!m) return null;
  if (!m.automatic) return hu.dedup.stagedSimilar(m.problem_id);
  return m.existing_is_fuller
    ? hu.dedup.stagedFuller(m.problem_id)
    : hu.dedup.stagedReplaces(m.problem_id);
}

/** The bank problem an imported problem is merged with on save: only certain matches (ADR-024 §5). */
export const autoMergeTarget = (
  matches: readonly DuplicateMatch[],
): DuplicateMatch | null => matches.find((m) => m.automatic) ?? null;
