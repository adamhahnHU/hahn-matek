/**
 * Answer layout of one task (ADR-019): which sub-parts (`a)`, `b)`, …) the task text has and which answer space sits
 * under each of them or at the end. Pure functions, unit-tested in `answer-parts.test.ts`.
 */
import type { AnswerBlock } from "../bindings/AnswerBlock";
import type { AnswerSpace } from "../bindings/AnswerSpace";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import { docBlocks, subpartParagraphEnds, type DocNode } from "../doc/doc";
import { defaultSpace } from "./answer-space";

export type Blocks = AnswerBlock[];

const none: AnswerSpace = { kind: "none" };

export interface PartListRange {
  node: DocNode;
  offset: number;
  count: number;
}

/**
 * Every top-level `a) b) c)` list of the task text in document order (ADR-019).
 * Érettségi statements often place a context paragraph, table or figure between `b)` and `c)`, which splits the
 * sub-parts into multiple `orderedList(type: "a")` blocks — collecting all of them ensures `c)`, `d)`, `e)`, …
 * all get answer spaces instead of capping at the first list.
 */
export function partLists(doc: JsonValue | null | undefined): PartListRange[] {
  const out: PartListRange[] = [];
  let offset = 0;
  for (const n of docBlocks(doc)) {
    if (n.type === "orderedList" && (n.attrs?.["type"] ?? "a") === "a") {
      const count = n.content?.length ?? 0;
      if (count > 0) {
        out.push({ node: n, offset, count });
        offset += count;
      }
    }
  }
  return out;
}

/** Number of sub-parts across all top-level `a)` lists (or paragraph-based `a), b), c), d)…` fallback). */
export function partCount(doc: JsonValue | null | undefined): number {
  const lists = partLists(doc);
  if (lists.length > 0) return lists.reduce((sum, l) => sum + l.count, 0);
  return subpartParagraphEnds(docBlocks(doc))?.size ?? 0;
}

/**
 * Statements of an Igaz/Hamis task (ADR-027 §3): the items of top-level `A. B. C.` lists, else the `a) b) c)`
 * sub-parts, else 0 (unknown).
 */
export function statementCount(doc: JsonValue | null | undefined): number {
  let upper = 0;
  for (const n of docBlocks(doc)) {
    if (n.type === "orderedList" && n.attrs?.["type"] === "A") upper += n.content?.length ?? 0;
  }
  return upper > 0 ? upper : partCount(doc);
}

export function partLabel(part: number): string {
  return `${String.fromCharCode(97 + (part % 26))})`;
}

export function blockAt(blocks: Blocks | null | undefined, part: number | null): AnswerBlock | undefined {
  return blocks?.find((b) => b.part === part);
}

/** Parts that no longer exist in the text: their spaces print at the end of the task. */
export function orphanParts(blocks: Blocks | null | undefined, count: number): number[] {
  return (blocks ?? []).flatMap((b) => (b.part !== null && b.part >= count ? [b.part] : []));
}

/** Whether the layout sets spaces per sub-part (rather than one common space at the end). */
export function isPerPart(blocks: Blocks | null | undefined, count: number): boolean {
  return count > 0 && (blocks ?? []).some((b) => b.part !== null && b.part < count);
}

/** The space of one slot (`none` when the slot is empty). */
export function spaceAt(blocks: Blocks | null | undefined, part: number | null): AnswerSpace {
  return blockAt(blocks, part)?.space ?? none;
}

/** Sets one slot; `none` (or `null`) empties it. Keeps the order: parts ascending, the end last. */
export function setSlot(blocks: Blocks | null | undefined, part: number | null, space: AnswerSpace | null): Blocks {
  const rest = (blocks ?? []).filter((b) => b.part !== part);
  const next = space && space.kind !== "none" ? [...rest, { part, space }] : rest;
  return next.sort((x, y) => (x.part ?? Infinity) - (y.part ?? Infinity));
}

/** The single space of a task without per-part layout (`null` = follow the default). */
export function singleSpace(blocks: Blocks | null | undefined): AnswerSpace | null {
  if (!blocks) return null;
  const b = blockAt(blocks, null) ?? blocks[0];
  return b?.space ?? none;
}

/** "Egy közös hely": the layout becomes one end block (`null` space = follow the default). */
export function toSingle(space: AnswerSpace | null): Blocks | null {
  return space === null ? null : [{ part: null, space }];
}

/** "Részfeladatonként": every part gets a sensible space (the current one, else four lines); the end stays empty. */
export function toPerPart(current: AnswerSpace, count: number): Blocks {
  const base = current.kind === "none" ? defaultSpace("lines") : current;
  const space = base.kind === "lines" ? { ...base, count: Math.min(base.count, 4) } : base;
  return Array.from({ length: count }, (_, part) => ({ part, space: { ...space } }));
}

/** Compact check used to hide empty blocks from previews. */
export function isEmptySpace(space: AnswerSpace): boolean {
  return space.kind === "none";
}
