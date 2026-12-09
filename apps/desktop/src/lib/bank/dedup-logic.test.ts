import { describe, expect, it } from "vitest";

import type { DuplicateMatch } from "../bindings/DuplicateMatch";
import type { DuplicatePair } from "../bindings/DuplicatePair";
import type { MergePreview } from "../bindings/MergePreview";
import {
  autoMergeTarget,
  carriesAnything,
  mergeRequest,
  openPairs,
  solutionLabel,
  stagedDuplicateText,
} from "./dedup-logic";

const pair = (keep_id: number, other_id: number): DuplicatePair => ({
  keep_id,
  other_id,
  signals: ["content_hash"],
  similarity: 100,
  reason: "older",
  automatic: false,
});
const preview = (over: Partial<MergePreview> = {}): MergePreview => ({
  keep_id: 1,
  other_id: 2,
  reason: "has_solution",
  tags: [],
  chapter_hint: null,
  figures: 0,
  ...over,
});
const match = (over: Partial<DuplicateMatch> = {}): DuplicateMatch => ({
  problem_id: 7,
  signals: ["exam_key", "content_hash"],
  similarity: 100,
  existing_is_fuller: true,
  reason: "official_solution",
  automatic: true,
  ...over,
});

describe("duplicate review", () => {
  it("drops later pairs that mention a problem merged away", () => {
    expect(
      openPairs([pair(1, 2), pair(2, 3), pair(4, 5)], new Set([2])).map(
        (p) => p.keep_id,
      ),
    ).toEqual([4]);
  });

  it("asks to carry over only what exists and what is ticked", () => {
    const p = preview({ tags: ["10.B"], figures: 1 });
    expect(carriesAnything(preview())).toBe(false);
    expect(carriesAnything(p)).toBe(true);
    expect(
      mergeRequest(p, { tags: true, chapter: true, figures: false }),
    ).toEqual({
      canonical_id: 1,
      merged_id: 2,
      absorb_tags: true,
      absorb_chapter_hint: false,
      absorb_figures: false,
    });
    expect(
      mergeRequest(p, { tags: false, chapter: false, figures: true }, "c")
        .subset_part,
    ).toBe("c");
  });

  it("labels the solution of each version", () => {
    expect(
      solutionLabel({ solution_origin: "official", solution_doc: null }),
    ).toBe("Hivatalos megoldás");
    expect(solutionLabel({ solution_doc: { type: "doc" } })).toBe(
      "Van megoldás",
    );
    expect(solutionLabel({ solution_doc: null })).toBe("Nincs megoldás");
  });

  it("merges an imported copy automatically only on a certain match", () => {
    expect(
      autoMergeTarget([match({ automatic: false }), match({ problem_id: 9 })])
        ?.problem_id,
    ).toBe(9);
    expect(autoMergeTarget([match({ automatic: false })])).toBeNull();
    expect(stagedDuplicateText([])).toBeNull();
    expect(stagedDuplicateText([match()])).toContain("teljesebb változatban");
    expect(
      stagedDuplicateText([match({ existing_is_fuller: false })]),
    ).toContain("ez marad meg");
    expect(stagedDuplicateText([match({ automatic: false })])).toContain(
      "Duplikátumok között",
    );
  });
});

describe("sub-part wording", () => {
  it("uses the right article before the letter", async () => {
    const { hu } = await import("../i18n/hu");
    expect(hu.dedup.variantSubset("a")).toBe("csak az a) rész");
    expect(hu.dedup.variantSubset("c")).toBe("csak a c) rész");
    expect(hu.dedup.variantSubset("f")).toBe("csak az f) rész");
  });
});
