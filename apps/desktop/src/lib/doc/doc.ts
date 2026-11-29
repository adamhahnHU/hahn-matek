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

/** Millimetres → CSS px at 96 dpi. */
export function mmToPx(mm: number): number {
  return Math.round((mm * 96) / 25.4);
}
