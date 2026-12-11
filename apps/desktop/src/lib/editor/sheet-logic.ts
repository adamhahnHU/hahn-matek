/**
 * Pure worksheet logic (no Svelte, no IPC) — numbering, points, reordering, bank → sheet snapshots, Hungarian labels.
 * Everything here is unit-tested in `sheet-logic.test.ts`; the reactive store (`state/sheet.svelte.ts`) only wires it up.
 */
import type { DocType } from "../bindings/DocType";
import type { ExamSession } from "../bindings/ExamSession";
import type { Figure } from "../bindings/Figure";
import type { Problem } from "../bindings/Problem";
import type { ScoringGuide } from "../bindings/ScoringGuide";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import type { SheetGroup } from "../bindings/SheetGroup";
import type { SheetItem } from "../bindings/SheetItem";
import type { Worksheet } from "../bindings/Worksheet";
import type { WorksheetDoc } from "../bindings/WorksheetDoc";
import { asWorksheetDoc, type Variant } from "./contract";

/** Plain deep copy of reactive state (avoids `$state.snapshot` generics blowing up type instantiation). */
export function plain<T>(v: unknown): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

/** A version (csoport) of the sheet, by position in `doc.groups`. */
export type GroupKey = number;

/** Random stable id for sheet items / worksheets (uuid v4 when available). */
export function newId(): string {
  const c = globalThis.crypto;
  if (c && typeof c.randomUUID === "function") return c.randomUUID();
  return "id-" + Math.random().toString(36).slice(2) + Date.now().toString(36);
}

// ---------------------------------------------------------------------------------------------------------------
// Documents

/** An empty content document (one empty paragraph). */
export function emptyDoc(): JsonValue {
  return { type: "doc", content: [{ type: "paragraph" }] };
}

interface Node {
  type?: string;
  text?: string;
  attrs?: Record<string, unknown>;
  content?: Node[];
  marks?: { type: string }[];
}

/** True when a document has no text, math or figures (e.g. a fresh blank task). */
export function isDocEmpty(doc: JsonValue | null | undefined): boolean {
  if (!doc || typeof doc !== "object") return true;
  const walk = (n: Node): boolean => {
    if (n.type === "text" && n.text && n.text.trim() !== "") return false;
    if (n.type === "mathInline" || n.type === "mathDisplay" || n.type === "figure" || n.type === "figureRow") return false;
    return (n.content ?? []).every(walk);
  };
  return walk(doc as Node);
}

/** Containers whose schema needs at least one paragraph (`listItem`: `paragraph block*`, cells: `paragraph+`). */
const NEEDS_PARAGRAPH = new Set(["listItem", "tableCell", "tableHeader"]);

/**
 * A stored document made safe for the editor schema. The schema needs at least one figure in a `figureRow`; an
 * empty row (possible from older data or an import) would make the editor reject the whole document and open it
 * empty. It carries nothing, so it is dropped here. A list item or table cell whose only child was such a row gets
 * an empty paragraph instead, so it stays valid.
 */
export function toEditorDoc(doc: JsonValue | null | undefined): JsonValue {
  if (!doc || typeof doc !== "object") return emptyDoc();
  const clean = (n: Node): Node | null => {
    if (n.type === "figureRow" && !(n.content ?? []).some((c) => c.type === "figureRowItem")) return null;
    if (!n.content) return n;
    const content = n.content.map(clean).filter((c): c is Node => c !== null);
    if (content.length === 0 && n.content.length > 0 && NEEDS_PARAGRAPH.has(n.type ?? "")) {
      content.push({ type: "paragraph" });
    }
    return { ...n, content };
  };
  const out = clean(doc as Node) as Node;
  if (out.type === "doc" && (out.content ?? []).length === 0) return emptyDoc();
  return out as JsonValue;
}

/**
 * Brings an editor (Tiptap) document into the stored vocabulary of `hm_math_core::doc`: ordered lists always carry
 * `{start, type: "a" | "1"}` (Tiptap leaves `type` null for lists it creates — those are sub-parts `a)`), figure
 * attrs drop a null width, and unknown attrs are left alone.
 */
export function toStoredDoc(doc: JsonValue): JsonValue {
  const fix = (n: Node): Node => {
    const out: Node = { ...n };
    if (n.type === "orderedList") {
      const start = typeof n.attrs?.["start"] === "number" ? (n.attrs["start"] as number) : 1;
      out.attrs = { start, type: n.attrs?.["type"] === "1" ? "1" : "a" };
    } else if (n.type === "figure" && n.attrs) {
      const attrs: Record<string, unknown> = { ref: n.attrs["ref"] };
      if (typeof n.attrs["widthMm"] === "number") attrs["widthMm"] = n.attrs["widthMm"];
      if (n.attrs["align"] === "left" || n.attrs["align"] === "right") {
        attrs["align"] = n.attrs["align"];
        // Text wrap (ADR-026): written only when on; a centered figure never wraps.
        if (n.attrs["wrap"] === true) attrs["wrap"] = true;
      }
      out.attrs = attrs;
    } else if (n.type === "figureRow") {
      const gap = n.attrs?.["gapMm"];
      if (typeof gap === "number") out.attrs = { gapMm: gap };
      else delete out.attrs;
    } else if (n.type === "figureRowItem") {
      out.attrs = { ref: n.attrs?.["ref"] };
    } else if ((n.type === "tableCell" || n.type === "tableHeader") && n.attrs) {
      const attrs: Record<string, unknown> = {};
      if (typeof n.attrs["colspan"] === "number" && n.attrs["colspan"] > 1) attrs["colspan"] = n.attrs["colspan"];
      if (typeof n.attrs["rowspan"] === "number" && n.attrs["rowspan"] > 1) attrs["rowspan"] = n.attrs["rowspan"];
      if (Object.keys(attrs).length > 0) out.attrs = attrs;
      else delete out.attrs;
    }
    if (n.content) out.content = n.content.map(fix);
    return out;
  };
  return fix(doc as Node) as JsonValue;
}

/** Appends a figure reference (own block) to a document. */
export function appendFigureRef(doc: JsonValue, ref: string): JsonValue {
  const d = (doc && typeof doc === "object" ? plain<JsonValue>(doc) : emptyDoc()) as Node;
  const content = d.content ?? [];
  // A trailing empty paragraph (blank task) is replaced instead of keeping an empty line above the figure.
  const last = content[content.length - 1];
  if (last && last.type === "paragraph" && !(last.content && last.content.length) && content.length > 1) content.pop();
  content.push({ type: "figure", attrs: { ref } });
  d.content = content;
  return d as JsonValue;
}

/** Ids referenced by `figure` and `figureRowItem` nodes, in document order. */
export function figureRefs(doc: JsonValue | null): string[] {
  const out: string[] = [];
  const walk = (n: Node) => {
    if ((n.type === "figure" || n.type === "figureRowItem") && typeof n.attrs?.["ref"] === "string") out.push(n.attrs["ref"] as string);
    (n.content ?? []).forEach(walk);
  };
  if (doc && typeof doc === "object") walk(doc as Node);
  return out;
}

// ---------------------------------------------------------------------------------------------------------------
// Numbering & points

/** "1." "2." … from position. */
export function taskNumber(index: number): string {
  return `${index + 1}.`;
}

/** Sum of the set points of a group (unset points count as 0). */
export function totalPoints(items: readonly SheetItem[]): number {
  return items.reduce((sum, it) => sum + (it.points ?? 0), 0);
}

/** Parses the teacher's points input ("6", " 6 ", "6 pont"); empty → null; negative/invalid → null. */
export function parsePoints(input: string): number | null {
  const m = input.trim().match(/^(\d{1,3})/);
  if (!m) return null;
  const n = Number(m[1]);
  return Number.isFinite(n) && n >= 0 ? Math.min(n, MAX_POINTS) : null;
}

export const MAX_POINTS = 99;

/** Arrow up/down on the points field: empty starts at 1 (up) / stays empty (down); clamped to 0–99. */
export function stepPoints(current: number | null, delta: 1 | -1): number | null {
  if (current === null) return delta === 1 ? 1 : null;
  return Math.max(0, Math.min(MAX_POINTS, current + delta));
}

// ---------------------------------------------------------------------------------------------------------------
// Reordering

/** Moves `from` to `to` (indices in the original array) and returns a new array. */
export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
  const out = list.slice();
  if (from < 0 || from >= out.length) return out;
  const clamped = Math.max(0, Math.min(out.length - 1, to));
  const [it] = out.splice(from, 1);
  out.splice(clamped, 0, it as T);
  return out;
}

/**
 * Moves the item at `from` so it lands at the *insertion gap* `gap` (0 = before the first item, length = after the
 * last) — the semantics of a drop indicator between blocks.
 */
export function moveToGap<T>(list: readonly T[], from: number, gap: number): T[] {
  const to = gap > from ? gap - 1 : gap;
  return moveItem(list, from, to);
}

/** Inserts items at a gap index (clamped). */
export function insertAt<T>(list: readonly T[], gap: number, items: readonly T[]): T[] {
  const at = Math.max(0, Math.min(list.length, gap));
  return [...list.slice(0, at), ...items, ...list.slice(at)];
}

/** Orders a generated version's items to mirror its source (by `pair_id`); items whose source is gone keep their order at the end. */
export function alignGroup(source: readonly SheetItem[], items: readonly SheetItem[]): SheetItem[] {
  const index = new Map(source.map((a, i) => [a.id, i]));
  const paired = items.filter((b) => b.pair_id != null && index.has(b.pair_id));
  const orphans = items.filter((b) => !(b.pair_id != null && index.has(b.pair_id)));
  paired.sort((x, y) => (index.get(x.pair_id!) ?? 0) - (index.get(y.pair_id!) ?? 0));
  return [...paired, ...orphans];
}

// ---------------------------------------------------------------------------------------------------------------
// Versions (csoportok)

/** `null` for a single version, else A, B, C … by position (mirrors `hm_store::group_label`). */
export function groupLabel(index: number, count: number): string | null {
  if (count <= 1) return null;
  let n = index;
  let out = "";
  for (;;) {
    out = String.fromCharCode(65 + (n % 26)) + out;
    if (n < 26) break;
    n = Math.floor(n / 26) - 1;
  }
  return out;
}

/** A new, empty version. */
export function newGroup(items: SheetItem[] = [], generatedFrom: string | null = null): SheetGroup {
  return { id: newId(), items, generated_from: generatedFrom };
}

/** True when the version mirrors another one that still exists (its items carry `pair_id`s). */
export function isGenerated(groups: readonly SheetGroup[], index: number): boolean {
  const g = groups[index];
  return !!g && g.generated_from != null && groups.some((x) => x.id === g.generated_from);
}

/** Index of the version `index` was generated from, or -1. */
export function sourceIndex(groups: readonly SheetGroup[], index: number): number {
  const from = groups[index]?.generated_from;
  return from == null ? -1 : groups.findIndex((x) => x.id === from);
}

/** Appends a version; returns the new list and the index of the new version. */
export function addGroup(groups: readonly SheetGroup[], group: SheetGroup): { groups: SheetGroup[]; index: number } {
  return { groups: [...groups, group], index: groups.length };
}

/** Removes a version (the last one cannot be removed). Versions generated from it become independent. */
export function removeGroup(groups: readonly SheetGroup[], index: number): SheetGroup[] {
  if (groups.length <= 1 || index < 0 || index >= groups.length) return groups.slice();
  const gone = groups[index]!.id;
  return groups
    .filter((_, i) => i !== index)
    .map((g) => (g.generated_from === gone ? { ...g, generated_from: null } : g));
}

/** After removing version `removed`, the tab to show: the neighbour that now sits at that position. */
export function tabAfterRemoval(removed: number, remaining: number): number {
  return Math.max(0, Math.min(removed, remaining - 1));
}

// ---------------------------------------------------------------------------------------------------------------
// Bank → sheet (ADR-005 §6: a copy, not a link)

const SESSION_HU: Record<ExamSession, string> = { majus: "május", oktober: "október", februar: "február" };

/** Teacher-facing source line, e.g. "Érettségi 2011. május • I/3" or "Sokszínű 10. • 145/8". */
export function sourceLabel(p: Pick<Problem, "source" | "source_ref" | "exam_part" | "exam_number">): string | null {
  const s = p.source;
  if (!s) return p.source_ref ? p.source_ref : null;
  if (s.kind === "erettsegi") {
    const head = s.exam_level === "emelt" ? "Emelt érettségi" : "Érettségi";
    const when = [s.exam_year != null ? `${s.exam_year}.` : null, s.exam_session ? SESSION_HU[s.exam_session] : null]
      .filter(Boolean)
      .join(" ");
    const part = p.exam_part ? p.exam_part.replace(/\.$/, "") : null;
    const ref = part && p.exam_number != null ? `${part}/${p.exam_number}` : part ?? (p.exam_number != null ? String(p.exam_number) : p.source_ref);
    const title = when ? `${head} ${when}` : s.short_label;
    return ref ? `${title} • ${ref}` : title;
  }
  return p.source_ref ? `${s.short_label} • ${p.source_ref}` : s.short_label;
}

/** Snapshot of a bank problem as a new group A item. */
export function itemFromProblem(p: Problem): SheetItem {
  return {
    id: newId(),
    origin_problem_id: p.id,
    points: p.official_points ?? p.ajanlott_pontszam ?? null,
    content_doc: plain<JsonValue>(p.content_doc),
    solution_doc: p.solution_doc == null ? null : plain<JsonValue>(p.solution_doc),
    diagrams: plain<Figure[]>(p.diagrams),
    meta: {
      evfolyam: p.evfolyam,
      szint: p.szint,
      temakor_fo: p.temakor_fo,
      temakor_al: p.temakor_al,
      nehezseg: p.nehezseg,
      source_label: sourceLabel(p),
    },
    pair_id: null,
    verification: null,
    answers: null,
    // The official scoring guide travels with the copy (ADR-020).
    ...(p.scoring_guide == null ? {} : { scoring_guide: plain<ScoringGuide>(p.scoring_guide) }),
    ...(p.solution_origin == null ? {} : { solution_origin: p.solution_origin }),
  };
}

/** A blank task the teacher writes from scratch. */
export function blankItem(): SheetItem {
  return {
    id: newId(),
    origin_problem_id: null,
    points: null,
    content_doc: emptyDoc(),
    solution_doc: null,
    diagrams: [],
    meta: {
      evfolyam: 10,
      szint: "kozepszint",
      temakor_fo: "szamelmelet_algebra",
      temakor_al: null,
      nehezseg: 2,
      source_label: null,
    },
    pair_id: null,
    verification: null,
    answers: null,
  };
}

/** Fresh, unsaved worksheet. */
export function newWorksheet(title = ""): Worksheet {
  const doc: WorksheetDoc = asWorksheetDoc({
    subtitle: "",
    date: "",
    header: { name: true, class: true, date: true, group: true },
    layout: { two_columns: false },
    groups: [newGroup()],
    // Empty / null = follow the teacher's print preferences (Beállítások → Nyomtatás).
    header_layout: null,
    default_answer: null,
    grading_footer: false,
  });
  return { id: null, uuid: newId(), title, doc_type: "temazaro", doc, is_draft: true, updated_at: null };
}

// ---------------------------------------------------------------------------------------------------------------
// Hungarian formatting

const MONTHS = [
  "január",
  "február",
  "március",
  "április",
  "május",
  "június",
  "július",
  "augusztus",
  "szeptember",
  "október",
  "november",
  "december",
];

/** "2026. november 28." from a Date or an ISO-ish timestamp (anything `Date` parses); unknown → "". */
export function huDate(value: Date | string | null | undefined): string {
  if (!value) return "";
  const d = value instanceof Date ? value : new Date(value.includes("T") || value.includes("Z") ? value : value.replace(" ", "T"));
  if (Number.isNaN(d.getTime())) return "";
  return `${d.getFullYear()}. ${MONTHS[d.getMonth()]} ${d.getDate()}.`;
}

/** "14:05" local time from a timestamp, or "". */
export function huTime(value: string | null | undefined): string {
  if (!value) return "";
  const d = new Date(value.includes("T") || value.includes("Z") ? value : value.replace(" ", "T"));
  if (Number.isNaN(d.getTime())) return "";
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Friendly file name from the title: "10.B – Másodfokú egyenletek" → "10B_Masodfoku_egyenletek_A.pdf". */
export function exportFileName(title: string, docType: DocType, variant: Variant, ext: "pdf" | "docx", groupCount = 1): string {
  const base =
    title
      .normalize("NFD")
      .replace(/[̀-ͯ]/g, "")
      .replace(/[^A-Za-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "")
      .slice(0, 60) || (docType === "gyakorlo" ? "feladatsor" : "dolgozat");
  const parts = [base];
  if (variant.solutions) parts.push("megoldas");
  const label = groupLabel(variant.group, groupCount);
  if (label) parts.push(label);
  return `${parts.join("_")}.${ext}`;
}
