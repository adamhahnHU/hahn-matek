/** Virtual-list row model: cards plus, for one exam paper, `I. rész` / `II/A. rész` / `II/B. rész` dividers. */
import type { ExamPart } from "../bindings/ExamPart";
import type { ProblemCard } from "../bindings/ProblemCard";

export type Row = { kind: "card"; index: number } | { kind: "divider"; part: ExamPart };

/**
 * Rows for `ordering: "exam_paper"`: a divider before the first card of every exam part (cards without a part
 * get none). `items` is the fully loaded, `exam_number`-ordered list.
 */
export function examPaperRows(items: readonly (Pick<ProblemCard, "exam_part"> | undefined)[]): Row[] {
  const rows: Row[] = [];
  let current: ExamPart | null | undefined;
  items.forEach((item, index) => {
    const part = item?.exam_part ?? null;
    if (part && part !== current) rows.push({ kind: "divider", part });
    current = part;
    rows.push({ kind: "card", index });
  });
  return rows;
}
