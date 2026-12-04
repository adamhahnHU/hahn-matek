/** Tiptap document vocabulary (ADR-015, `hm_math_core::doc`) — typed view + pure helpers for DocView. */
import type { JsonValue } from "../bindings/serde_json/JsonValue";

export interface DocMark {
  type: string;
}

export interface DocNode {
  type: string;
  attrs?: Record<string, unknown>;
  content?: DocNode[];
  text?: string;
  marks?: DocMark[];
}

/** Block children of a document, tolerating `null`, a bare block list, or malformed input. */
export function docBlocks(doc: JsonValue | null | undefined): DocNode[] {
  if (!doc || typeof doc !== "object") return [];
  if (Array.isArray(doc)) return (doc as unknown[]).filter(isNode);
  const node = doc as unknown as DocNode;
  if (node.type === "doc") return (node.content ?? []).filter(isNode);
  return isNode(node) ? [node] : [];
}

function isNode(v: unknown): v is DocNode {
  return !!v && typeof v === "object" && typeof (v as DocNode).type === "string";
}

export function children(n: DocNode): DocNode[] {
  return Array.isArray(n.content) ? n.content.filter(isNode) : [];
}

export function latexOf(n: DocNode): string {
  const v = n.attrs?.["latex"];
  return typeof v === "string" ? v : "";
}

export function hasMark(n: DocNode, type: string): boolean {
  return !!n.marks?.some((m) => m.type === type);
}

const LETTERS = "abcdefghijklmnopqrstuvwxyz";

/** Hungarian list markers: type "a" → `a)` `b)` … (sub-parts), type "1" → `1.` `2.` …. */
export function listMarker(type: unknown, start: unknown, index: number): string {
  const s = typeof start === "number" && start > 0 ? start : 1;
  const n = s + index;
  if (type === "a") {
    let label = "";
    let k = n;
    while (k > 0) {
      k -= 1;
      label = LETTERS[k % 26] + label;
      k = Math.floor(k / 26);
    }
    return `${label})`;
  }
  return `${n}.`;
}

export type FigureAlign = "left" | "center" | "right";

export function alignOf(n: DocNode): FigureAlign {
  const a = n.attrs?.["align"];
  return a === "left" || a === "right" ? a : "center";
}

/** True when `blocks` contains at least one `a), b), c)…` ordered list with items. */
export function hasAlphaSubparts(blocks: readonly DocNode[]): boolean {
  return blocks.some((b) => b.type === "orderedList" && (b.attrs?.["type"] ?? "a") === "a" && children(b).length > 0);
}

function stripSubpartPrefix(inlines: DocNode[]): { letter: number; rest: DocNode[] } | null {
  const first = inlines[0];
  if (!first || first.type !== "text" || typeof first.text !== "string") return null;
  const trimmed = first.text.trimStart();
  if (trimmed.length < 2) return null;
  const code = trimmed.charCodeAt(0);
  if (code < 97 || code > 122 || trimmed[1] !== ")") return null;
  const after = trimmed.slice(2);
  if (after.length > 0 && !/^\s/.test(after)) return null;
  const rest: DocNode[] = [];
  const afterTrimmed = after.trimStart();
  if (afterTrimmed.length > 0) rest.push({ ...first, text: afterTrimmed });
  for (let i = 1; i < inlines.length; i++) {
    const it = inlines[i]!;
    if (i === 1 && rest.length === 0 && it.type === "text" && typeof it.text === "string") {
      const t2 = it.text.trimStart();
      if (t2.length > 0) rest.push({ ...it, text: t2 });
      continue;
    }
    rest.push(it);
  }
  return { letter: code - 97, rest };
}

function isClosingSolutionParagraph(inlines: DocNode[]): boolean {
  const first = inlines[0];
  if (!first || first.type !== "text" || typeof first.text !== "string") return false;
  const t = first.text.trimStart();
  return t.startsWith("Válasz:") || t.startsWith("Ellenőrzés:") || t.startsWith("Következtetés:") || t.startsWith("Megjegyzés:");
}

/**
 * When a task's sub-parts (`a)`, `b)`, `c)`, `d)`, …) are written as top-level paragraphs rather than an
 * `orderedList`, returns the inclusive end block index for each sub-part (any count `N >= 2`).
 */
export function subpartParagraphEnds(blocks: readonly DocNode[]): Set<number> | null {
  const starts: number[] = [];
  let expected = 0;
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i]!;
    if (b.type === "paragraph") {
      const m = stripSubpartPrefix(children(b));
      if (m && m.letter === expected) {
        starts.push(i);
        expected += 1;
      }
    }
  }
  if (starts.length < 2) return null;
  const ends = new Set<number>();
  for (let i = 0; i < starts.length; i++) {
    ends.add(i + 1 < starts.length ? starts[i + 1]! - 1 : blocks.length - 1);
  }
  return ends;
}

/** True when a document has sub-parts (either `orderedList(a)` or paragraph-based `a), b), c)…`). */
export function docHasSubparts(blocks: readonly DocNode[]): boolean {
  return hasAlphaSubparts(blocks) || subpartParagraphEnds(blocks) !== null;
}

/**
 * Mirrors Rust's `normalize_solution_blocks`: groups paragraph-based érettségi `**a)** ... / **b)** ... / **c)** ...`
 * sections into a single `orderedList(a)` so mixed érettségi + regular solutions render consistently on screen too.
 */
export function normalizeSolutionBlocks(blocks: readonly DocNode[]): DocNode[] {
  const starts: { idx: number; letter: number }[] = [];
  for (let i = 0; i < blocks.length; i++) {
    const b = blocks[i]!;
    if (b.type === "paragraph") {
      const m = stripSubpartPrefix(children(b));
      if (m) starts.push({ idx: i, letter: m.letter });
    }
  }
  const firstA = starts.findIndex((s) => s.letter === 0);
  if (firstA < 0) return blocks as DocNode[];
  const run: { idx: number; letter: number }[] = [];
  let expected = 0;
  for (let i = firstA; i < starts.length; i++) {
    if (starts[i]!.letter === expected) {
      run.push(starts[i]!);
      expected += 1;
    }
  }
  if (run.length < 2) return blocks as DocNode[];

  const listStart = run[0]!.idx;
  const lastStart = run[run.length - 1]!.idx;
  let listEnd = blocks.length;
  for (let i = lastStart + 1; i < blocks.length; i++) {
    const b = blocks[i]!;
    if (b.type === "paragraph" && isClosingSolutionParagraph(children(b))) {
      listEnd = i;
      break;
    }
  }

  const items: DocNode[] = [];
  for (let r = 0; r < run.length; r++) {
    const startIdx = run[r]!.idx;
    const endIdx = r + 1 < run.length ? run[r + 1]!.idx : listEnd;
    const itemBlocks: DocNode[] = [];
    const stripped = stripSubpartPrefix(children(blocks[startIdx]!));
    if (stripped && stripped.rest.length > 0) {
      itemBlocks.push({ type: "paragraph", content: stripped.rest });
    }
    for (let j = startIdx + 1; j < endIdx; j++) itemBlocks.push(blocks[j]!);
    if (itemBlocks.length === 0) itemBlocks.push({ type: "paragraph" });
    items.push({ type: "listItem", content: itemBlocks });
  }

  return [
    ...blocks.slice(0, listStart),
    { type: "orderedList", attrs: { start: 1, type: "a" }, content: items },
    ...blocks.slice(listEnd),
  ];
}

/** Millimetres → CSS px at 96 dpi. */
export function mmToPx(mm: number): number {
  return Math.round((mm * 96) / 25.4);
}
