/**
 * Header designer logic (ADR-018): pure operations on a `HeaderLayout` (add / move / resize / delete cells and rows),
 * the metadata of the field kinds, helpers for the list of document types, and the conversion of the pre-ADR-018
 * ordered field list. Everything returns new objects; the UI decides what to save.
 *
 * The limits and defaults mirror `hm_store::model` (`HeaderLayout::sanitize`, `HeaderCellKind::default_*`); the
 * backend clamps again on save, so a drift can only cost a surprise, never a broken print.
 */
import type { CellStyle } from "../bindings/CellStyle";
import type { DocType } from "../bindings/DocType";
import type { DocTypeDef } from "../bindings/DocTypeDef";
import type { HAlign } from "../bindings/HAlign";
import type { HeaderCell } from "../bindings/HeaderCell";
import type { HeaderCellKind } from "../bindings/HeaderCellKind";
import type { HeaderField } from "../bindings/HeaderField";
import type { HeaderLayout } from "../bindings/HeaderLayout";
import type { HeaderRow } from "../bindings/HeaderRow";
import type { PrintPrefs } from "../bindings/PrintPrefs";

export const MAX_ROWS = 6;
export const MAX_ROW_CELLS = 6;
export const MIN_WIDTH = 1;
export const MAX_WIDTH = 12;
export const MAX_LABEL = 40;
export const MAX_TEXT = 80;
export const MAX_TYPES = 30;

/** Menu order of the field kinds. */
export const KIND_ORDER: HeaderCellKind[] = [
  "name",
  "class",
  "date",
  "group",
  "score",
  "grade",
  "time",
  "school",
  "teacher",
  "total_points",
  "custom",
  "score_table",
  "spacer",
];

const DEFAULT_LABEL: Record<HeaderCellKind, string> = {
  name: "Név:",
  class: "Osztály:",
  date: "Dátum:",
  group: "Csoport:",
  score: "Pontszám:",
  grade: "Jegy:",
  time: "Munkaidő:",
  school: "Iskola:",
  teacher: "Tanár:",
  total_points: "Összesen:",
  custom: "",
  score_table: "",
  spacer: "",
};

export function defaultLabel(kind: HeaderCellKind): string {
  return DEFAULT_LABEL[kind];
}

export function defaultStyle(kind: HeaderCellKind): CellStyle {
  switch (kind) {
    case "name":
    case "class":
    case "date":
    case "custom":
      return "line";
    case "score":
    case "grade":
      return "box";
    default:
      return "text";
  }
}

export function defaultWidth(kind: HeaderCellKind): number {
  switch (kind) {
    case "name":
      return 6;
    case "class":
    case "group":
    case "grade":
    case "spacer":
      return 2;
    case "score":
    case "school":
    case "teacher":
      return 4;
    case "score_table":
      return 12;
    default:
      return 3;
  }
}

/** Kinds whose style choice makes no sense (the table and the spacer ignore it). */
export function hasStyle(kind: HeaderCellKind): boolean {
  return kind !== "score_table" && kind !== "spacer";
}

/** Kinds with a label. */
export function hasLabel(kind: HeaderCellKind): boolean {
  return kind !== "score_table" && kind !== "spacer";
}

/** Kinds that take a fixed text (an automatic value exists for some, a free text for `custom`). */
export function hasText(kind: HeaderCellKind): boolean {
  return kind !== "score_table" && kind !== "spacer";
}

export function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

// ------------------------------------------------------------------------------------------------ cells

function uniqueCellId(layout: HeaderLayout, base: string): string {
  const used = new Set(layout.rows.flatMap((r) => r.cells.map((c) => c.id)));
  if (!used.has(base)) return base;
  for (let n = 2; ; n++) if (!used.has(`${base}-${n}`)) return `${base}-${n}`;
}

export function makeCell(layout: HeaderLayout, kind: HeaderCellKind): HeaderCell {
  return {
    id: uniqueCellId(layout, kind),
    kind,
    label: defaultLabel(kind),
    style: defaultStyle(kind),
    width: defaultWidth(kind),
    align: kind === "total_points" ? "right" : "left",
    text: null,
  };
}

export interface Located {
  row: number;
  index: number;
  cell: HeaderCell;
}

export function findCell(layout: HeaderLayout, id: string | null): Located | null {
  if (id == null) return null;
  for (let row = 0; row < layout.rows.length; row++) {
    const cells = layout.rows[row]!.cells;
    const index = cells.findIndex((c) => c.id === id);
    if (index >= 0) return { row, index, cell: cells[index]! };
  }
  return null;
}

export function cellCount(layout: HeaderLayout): number {
  return layout.rows.reduce((n, r) => n + r.cells.length, 0);
}

/** Whether another cell of `kind` may still be added (the score table is allowed once). */
export function canAddKind(layout: HeaderLayout, kind: HeaderCellKind, row: number): boolean {
  if (kind === "score_table" && layout.rows.some((r) => r.cells.some((c) => c.kind === "score_table"))) return false;
  const r = layout.rows[row];
  return !!r && r.cells.length < MAX_ROW_CELLS;
}

/** Adds a cell of `kind` at the end of `row`; returns the new layout and the new cell's id (`null` = refused). */
export function addCell(layout: HeaderLayout, row: number, kind: HeaderCellKind): { layout: HeaderLayout; id: string | null } {
  if (!canAddKind(layout, kind, row)) return { layout, id: null };
  const next = clone(layout);
  const cell = makeCell(next, kind);
  next.rows[row]!.cells.push(cell);
  return { layout: next, id: cell.id };
}

export function updateCell(layout: HeaderLayout, id: string, patch: Partial<Omit<HeaderCell, "id">>): HeaderLayout {
  const next = clone(layout);
  const at = findCell(next, id);
  if (!at) return layout;
  Object.assign(at.cell, patch);
  at.cell.width = clampWidth(at.cell.width);
  if (at.cell.label.length > MAX_LABEL) at.cell.label = at.cell.label.slice(0, MAX_LABEL);
  if (at.cell.text != null && at.cell.text.length > MAX_TEXT) at.cell.text = at.cell.text.slice(0, MAX_TEXT);
  return next;
}

/** Changes the kind of a cell. A label that still has the old default follows the new kind's default. */
export function changeKind(layout: HeaderLayout, id: string, kind: HeaderCellKind): HeaderLayout {
  const at = findCell(layout, id);
  if (!at || at.cell.kind === kind) return layout;
  if (kind === "score_table" && layout.rows.some((r) => r.cells.some((c) => c.kind === "score_table"))) return layout;
  const wasDefault = at.cell.label === defaultLabel(at.cell.kind);
  const styleWasDefault = at.cell.style === defaultStyle(at.cell.kind);
  return updateCell(layout, id, {
    kind,
    label: wasDefault ? defaultLabel(kind) : at.cell.label,
    style: styleWasDefault ? defaultStyle(kind) : at.cell.style,
  });
}

export function clampWidth(w: number): number {
  return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(Number.isFinite(w) ? w : MIN_WIDTH)));
}

export function setWidth(layout: HeaderLayout, id: string, width: number): HeaderLayout {
  const at = findCell(layout, id);
  if (!at || at.cell.width === clampWidth(width)) return layout;
  return updateCell(layout, id, { width: clampWidth(width) });
}

export function removeCell(layout: HeaderLayout, id: string): HeaderLayout {
  const next = clone(layout);
  const at = findCell(next, id);
  if (!at) return layout;
  next.rows[at.row]!.cells.splice(at.index, 1);
  if (next.rows[at.row]!.cells.length === 0) next.rows.splice(at.row, 1);
  return next;
}

export type Direction = "left" | "right" | "up" | "down";

/**
 * Moves a cell: left / right swap with the neighbour in the row; up / down move it to the end of the previous / next
 * row at the same index (a new row is opened when there is none, unless the cell is alone in its row).
 */
export function moveCell(layout: HeaderLayout, id: string, dir: Direction): HeaderLayout {
  const next = clone(layout);
  const at = findCell(next, id);
  if (!at) return layout;
  const row = next.rows[at.row]!;
  if (dir === "left" || dir === "right") {
    const j = at.index + (dir === "left" ? -1 : 1);
    if (j < 0 || j >= row.cells.length) return layout;
    [row.cells[at.index], row.cells[j]] = [row.cells[j]!, row.cells[at.index]!];
    return next;
  }
  const target = at.row + (dir === "up" ? -1 : 1);
  if (target < 0 || (target >= next.rows.length && row.cells.length === 1)) return layout;
  if (target >= next.rows.length) {
    if (next.rows.length >= MAX_ROWS) return layout;
    row.cells.splice(at.index, 1);
    next.rows.push({ cells: [at.cell], above_title: row.above_title });
    return next;
  }
  const dest = next.rows[target]!;
  if (dest.cells.length >= MAX_ROW_CELLS) return layout;
  row.cells.splice(at.index, 1);
  dest.cells.splice(Math.min(at.index, dest.cells.length), 0, at.cell);
  if (row.cells.length === 0) next.rows.splice(at.row, 1);
  return next;
}

export function canMove(layout: HeaderLayout, id: string, dir: Direction): boolean {
  return moveCell(layout, id, dir) !== layout;
}

/** Drag and drop: puts the cell at `index` of `row` (indexes as they are before the move; the cell leaves its place). */
export function moveCellTo(layout: HeaderLayout, id: string, row: number, index: number): HeaderLayout {
  const next = clone(layout);
  const at = findCell(next, id);
  if (!at || row < 0 || row >= next.rows.length) return layout;
  const dest = next.rows[row]!;
  if (at.row !== row && dest.cells.length >= MAX_ROW_CELLS) return layout;
  let to = Math.min(Math.max(index, 0), dest.cells.length);
  if (at.row === row && at.index < to) to -= 1;
  if (at.row === row && at.index === to) return layout;
  next.rows[at.row]!.cells.splice(at.index, 1);
  dest.cells.splice(to, 0, at.cell);
  // The source row may have emptied (indexes of `next.rows` shift only after the splice).
  return { ...next, rows: next.rows.filter((r) => r.cells.length > 0) };
}

// ------------------------------------------------------------------------------------------------ rows

export function addRow(layout: HeaderLayout, kind: HeaderCellKind = "custom"): { layout: HeaderLayout; id: string | null } {
  if (layout.rows.length >= MAX_ROWS) return { layout, id: null };
  const next = clone(layout);
  const cell = makeCell(next, kind);
  if (kind === "custom") cell.label = "";
  next.rows.push({ cells: [cell], above_title: false });
  return { layout: next, id: cell.id };
}

export function removeRow(layout: HeaderLayout, row: number): HeaderLayout {
  if (row < 0 || row >= layout.rows.length) return layout;
  const next = clone(layout);
  next.rows.splice(row, 1);
  return next;
}

/** Moves a row one place up or down among the rows of the same side of the title (above / below it). */
export function moveRow(layout: HeaderLayout, row: number, delta: -1 | 1): HeaderLayout {
  const r = layout.rows[row];
  if (!r) return layout;
  let j = row + delta;
  while (layout.rows[j] && layout.rows[j]!.above_title !== r.above_title) j += delta;
  if (!layout.rows[j]) return layout;
  const next = clone(layout);
  [next.rows[row], next.rows[j]] = [next.rows[j]!, next.rows[row]!];
  return next;
}

export function setAboveTitle(layout: HeaderLayout, row: number, above: boolean): HeaderLayout {
  if (!layout.rows[row] || layout.rows[row]!.above_title === above) return layout;
  const next = clone(layout);
  next.rows[row]!.above_title = above;
  return next;
}

/** Rows in print order: the rows above the title, then (after the title) the others. */
export function printOrder(layout: HeaderLayout): { above: { row: HeaderRow; index: number }[]; below: { row: HeaderRow; index: number }[] } {
  const all = layout.rows.map((row, index) => ({ row, index }));
  return { above: all.filter((x) => x.row.above_title), below: all.filter((x) => !x.row.above_title) };
}

export function hasKind(layout: HeaderLayout, kind: HeaderCellKind): boolean {
  return layout.rows.some((r) => r.cells.some((c) => c.kind === kind));
}

/** Whether the effective layout prints the sheet's date / subtitle (drives the inputs of the sheet form). */
export function usesDate(layout: HeaderLayout): boolean {
  return layout.rows.some((r) => r.cells.some((c) => c.kind === "date" && !(c.text ?? "").trim()));
}

export function usesSubtitle(layout: HeaderLayout): boolean {
  return layout.title.show && layout.title.show_subtitle;
}

export function setAlign(layout: HeaderLayout, id: string, align: HAlign): HeaderLayout {
  return updateCell(layout, id, { align });
}

// ------------------------------------------------------------------------------------------------ legacy

const LEGACY_KIND: Record<HeaderField, HeaderCellKind> = {
  name: "name",
  class: "class",
  date: "date",
  group: "group",
  score: "score",
  grade: "grade",
  time: "time",
  school: "school",
  teacher: "teacher",
  total_points: "total_points",
};

/** The pre-ADR-018 ordered field list as a layout: up to three equal columns per row (mirrors the backend). */
export function layoutFromLegacyFields(fields: readonly HeaderField[]): HeaderLayout {
  const seen = fields.filter((f, i) => fields.indexOf(f) === i);
  const layout: HeaderLayout = { title: { show: true, size: "medium", align: "center", show_subtitle: true }, rows: [], rule_below: true };
  let spacers = 0;
  for (let i = 0; i < seen.length; i += 3) {
    const cells: HeaderCell[] = seen.slice(i, i + 3).map((f) => {
      const kind = LEGACY_KIND[f];
      const cell = makeCell(layout, kind);
      cell.width = 4;
      cell.align = "left";
      cell.style = f === "name" || f === "class" || f === "date" || f === "score" || f === "grade" ? "line" : "text";
      if (f === "score") cell.label = "Elért pontszám:";
      if (f === "grade") cell.label = "Érdemjegy:";
      // Reserve the id so the next cell of this chunk gets a different one.
      layout.rows.push({ cells: [cell], above_title: false });
      return cell;
    });
    layout.rows.splice(layout.rows.length - cells.length, cells.length);
    while (seen.length > 3 && cells.length < 3) {
      spacers += 1;
      cells.push({ ...makeCell(layout, "spacer"), id: `spacer-${spacers}`, width: 4 });
    }
    layout.rows.push({ cells, above_title: false });
  }
  return layout;
}

// ------------------------------------------------------------------------------------------------ document types

/** The definition of `id`; an unknown id resolves to the first type (ADR-018). */
export function resolveDocType(prefs: Pick<PrintPrefs, "doc_types">, id: DocType): DocTypeDef {
  return prefs.doc_types.find((d) => d.id === id) ?? prefs.doc_types[0]!;
}

/** Whether `id` is one of the known types (an unknown id is shown as the first type). */
export function isKnownType(prefs: Pick<PrintPrefs, "doc_types">, id: DocType): boolean {
  return prefs.doc_types.some((d) => d.id === id);
}

function fold(s: string): string {
  return s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .replace(/[őŐ]/g, "o")
    .replace(/[űŰ]/g, "u");
}

export function slug(name: string): string {
  return fold(name)
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 40);
}

/** Initials of a name as a file code (1–4 upper-case ASCII letters / digits); `X` when nothing usable. */
export function suggestFileCode(name: string): string {
  const words = fold(name)
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean);
  const initials = words.map((w) => w[0]!.toUpperCase()).join("");
  const code = words.length >= 2 ? initials : (words[0] ?? "").slice(0, 2).toUpperCase();
  return code.slice(0, 4) || "X";
}

export function sanitizeFileCode(code: string): string {
  return fold(code)
    .replace(/[^A-Za-z0-9]/g, "")
    .toUpperCase()
    .slice(0, 4);
}

/** Stable id for a new type: `slug(name)` + `-` + 4 random base36 characters (never changes on rename). */
export function newTypeId(name: string, existing: readonly DocType[], random: () => number = Math.random): DocType {
  const base = slug(name) || "tipus";
  for (;;) {
    const tail = Array.from({ length: 4 }, () => Math.floor(random() * 36).toString(36)).join("");
    const id = `${base}-${tail}`;
    if (!existing.includes(id)) return id;
  }
}

/** A blank custom type: title, a name / class row and a points box. */
export function newBlankType(name: string, existing: readonly DocType[]): DocTypeDef {
  const layout: HeaderLayout = { title: { show: true, size: "medium", align: "center", show_subtitle: false }, rows: [], rule_below: true };
  const first = makeCell(layout, "name");
  const second = { ...makeCell({ ...layout, rows: [{ cells: [first], above_title: false }] }, "class") };
  const third = { ...makeCell({ ...layout, rows: [{ cells: [first, second], above_title: false }] }, "score"), width: 3 };
  layout.rows.push({ cells: [first, second, third], above_title: false });
  return {
    id: newTypeId(name, existing),
    name,
    file_code: suggestFileCode(name),
    builtin: false,
    header: layout,
    default_answer: { kind: "lines", count: 4 },
    two_columns: false,
    number_style: null,
    points_placement: null,
  };
}

/** A copy of `src` as a new custom type. */
export function duplicateType(src: DocTypeDef, name: string, existing: readonly DocType[]): DocTypeDef {
  const copy = clone(src);
  copy.id = newTypeId(name, existing);
  copy.name = name;
  copy.builtin = false;
  copy.file_code = suggestFileCode(name);
  return copy;
}

/** `Másolat – X` / `Másolat – X (2)` … unique among the names. */
export function copyName(prefix: string, name: string, names: readonly string[]): string {
  const base = `${prefix} ${name}`.slice(0, 60);
  if (!names.includes(base)) return base;
  for (let n = 2; ; n++) {
    const cand = `${base} (${n})`.slice(0, 60);
    if (!names.includes(cand)) return cand;
  }
}

/** `Új típus`, `Új típus (2)` … */
export function uniqueName(base: string, names: readonly string[]): string {
  if (!names.includes(base)) return base;
  for (let n = 2; ; n++) if (!names.includes(`${base} (${n})`)) return `${base} (${n})`;
}

/** Layout printed on a sheet: its own override, otherwise the type's. */
export function effectiveLayout(own: HeaderLayout | null | undefined, prefs: Pick<PrintPrefs, "doc_types">, docType: DocType): HeaderLayout {
  return own ?? resolveDocType(prefs, docType).header;
}

export function sameLayout(a: HeaderLayout, b: HeaderLayout): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}
