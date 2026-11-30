/**
 * Print preferences logic (Beállítások → Nyomtatás): defaults mirroring `hm_store::PrintPrefs::default()`, the ordered
 * header-field checklist (Fel / Le), font-size steps, and the effective header fields of a sheet.
 */
import type { DocType } from "../bindings/DocType";
import type { HeaderField } from "../bindings/HeaderField";
import type { PrintPrefs } from "../bindings/PrintPrefs";

/** Canonical order of all header fields (also the order of unchecked rows). */
export const ALL_HEADER_FIELDS: HeaderField[] = ["name", "class", "date", "group", "score", "grade", "time", "school", "teacher", "total_points"];

export function defaultPrintPrefs(): PrintPrefs {
  return {
    temazaro: {
      header_fields: ["name", "class", "date", "group", "score", "grade"],
      default_answer: { kind: "lines", count: 6 },
      two_columns: false,
    },
    gyakorlo: { header_fields: ["date", "total_points"], default_answer: { kind: "none" }, two_columns: false },
    number_style: "feladat",
    points_placement: "right",
    show_source_on_student_sheet: false,
    font_size_pt: 11,
    school_name: "",
    teacher_name: "",
    time_minutes: 45,
    page_numbers: true,
  };
}

export interface ChecklistRow {
  field: HeaderField;
  on: boolean;
}

/** Selected fields in print order first, then the unselected ones in canonical order. */
export function checklist(selected: readonly HeaderField[]): ChecklistRow[] {
  const on = selected.filter((f, i) => selected.indexOf(f) === i);
  return [...on.map((field) => ({ field, on: true })), ...ALL_HEADER_FIELDS.filter((f) => !on.includes(f)).map((field) => ({ field, on: false }))];
}

/** Moves a selected field one place up or down (no-op at the ends or for unselected fields). */
export function moveField(selected: readonly HeaderField[], field: HeaderField, delta: -1 | 1): HeaderField[] {
  const out = selected.slice();
  const i = out.indexOf(field);
  const j = i + delta;
  if (i < 0 || j < 0 || j >= out.length) return out;
  [out[i], out[j]] = [out[j]!, out[i]!];
  return out;
}

/** Ticks a field on (inserted before the first selected field that comes later in canonical order) or off. */
export function toggleField(selected: readonly HeaderField[], field: HeaderField, on: boolean): HeaderField[] {
  const has = selected.includes(field);
  if (!on) return has ? selected.filter((f) => f !== field) : selected.slice();
  if (has) return selected.slice();
  const rank = ALL_HEADER_FIELDS.indexOf(field);
  const at = selected.findIndex((f) => ALL_HEADER_FIELDS.indexOf(f) > rank);
  const out = selected.slice();
  out.splice(at < 0 ? out.length : at, 0, field);
  return out;
}

/** Fields printed on a sheet: its own list when set, otherwise the document type's defaults. */
export function effectiveHeaderFields(own: readonly HeaderField[], docType: DocType, prefs: PrintPrefs): HeaderField[] {
  return own.length > 0 ? own.slice() : prefs[docType].header_fields.slice();
}

export const FONT_SIZES = [
  { id: "small", pt: 10 },
  { id: "normal", pt: 11 },
  { id: "large", pt: 12 },
] as const;
export type FontSizeId = (typeof FONT_SIZES)[number]["id"];

/** The closest named font size for a stored point size (10–13). */
export function fontSizeId(pt: number): FontSizeId {
  if (pt <= 10) return "small";
  if (pt >= 12) return "large";
  return "normal";
}

export function fontSizePt(id: FontSizeId): number {
  return FONT_SIZES.find((f) => f.id === id)?.pt ?? 11;
}

/** Working time field: whole minutes 0–300 (0 = blank line). */
export function parseMinutes(text: string): number {
  const n = Number.parseInt(text.replace(/\D/g, ""), 10);
  return Number.isFinite(n) ? Math.min(300, Math.max(0, n)) : 0;
}
