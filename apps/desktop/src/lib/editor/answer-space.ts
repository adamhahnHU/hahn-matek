/**
 * Answer space under a task (Válaszhely): kinds, defaults, resolution order and the stepper / preset logic of the
 * picker. Pure functions, unit-tested in `answer-space.test.ts`.
 */
import type { AnswerSpace } from "../bindings/AnswerSpace";
import { hu } from "../i18n/hu";

export type AnswerKind = AnswerSpace["kind"];

/** Order of the tiles in the picker. */
export const ANSWER_KINDS: AnswerKind[] = ["none", "lines", "grid", "blank", "coordinate", "value_table", "short_answer"];

export const MIN_LINES = 1;
export const MAX_LINES = 30;
export const AXIS_LIMIT = 20;
export const MIN_TABLE_COLUMNS = 2;
export const MAX_TABLE_COLUMNS = 9;

/** Height presets for blank / grid space (mm on paper). */
export const HEIGHT_PRESETS = [
  { id: "small", mm: 30 },
  { id: "medium", mm: 60 },
  { id: "large", mm: 100 },
  { id: "half", mm: 130 },
] as const;
export type HeightPresetId = (typeof HEIGHT_PRESETS)[number]["id"];

/** A sensible starting value for each kind. */
export function defaultSpace(kind: AnswerKind): AnswerSpace {
  switch (kind) {
    case "none":
      return { kind: "none" };
    case "lines":
      return { kind: "lines", count: 6 };
    case "grid":
      return { kind: "grid", height_mm: 60 };
    case "blank":
      return { kind: "blank", height_mm: 60 };
    case "coordinate":
      return { kind: "coordinate", x_min: -5, x_max: 5, y_min: -5, y_max: 5 };
    case "value_table":
      return { kind: "value_table", header: "x", values: ["-2", "-1", "0", "1", "2"], row_label: "f(x)" };
    case "short_answer":
      return { kind: "short_answer", unit: null, label: null, boxed: false };
  }
}

/** Switching kind keeps the current setting when the kind is the same, otherwise starts from the kind's default. */
export function switchKind(current: AnswerSpace | null, kind: AnswerKind): AnswerSpace {
  return current && current.kind === kind ? current : defaultSpace(kind);
}

/**
 * What a task actually gets: its own setting, else the sheet's, else the teacher's print preference for the document
 * type, else nothing.
 */
export function resolveAnswer(item: AnswerSpace | null | undefined, sheetDefault: AnswerSpace | null | undefined, prefsDefault: AnswerSpace | null | undefined): AnswerSpace {
  return item ?? sheetDefault ?? prefsDefault ?? { kind: "none" };
}

export const clamp = (n: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, n));

/** +/− stepper for the number of dotted lines. */
export function stepLines(count: number, delta: number): number {
  return clamp(Math.round(count) + delta, MIN_LINES, MAX_LINES);
}

export function heightMm(space: AnswerSpace): number | null {
  return space.kind === "grid" || space.kind === "blank" ? space.height_mm : null;
}

/** The preset a height belongs to (exact match only: a custom height selects none). */
export function presetOf(mm: number): HeightPresetId | null {
  return HEIGHT_PRESETS.find((p) => p.mm === mm)?.id ?? null;
}

export function withHeightPreset(space: AnswerSpace, id: HeightPresetId): AnswerSpace {
  const mm = HEIGHT_PRESETS.find((p) => p.id === id)?.mm ?? 60;
  return space.kind === "grid" || space.kind === "blank" ? { ...space, height_mm: mm } : space;
}

export type AxisKey = "x_min" | "x_max" | "y_min" | "y_max";

/** Moves one end of a coordinate range by `delta`; the range always keeps at least 1 unit and stays within ±20. */
export function stepRange(space: Extract<AnswerSpace, { kind: "coordinate" }>, key: AxisKey, delta: number): AnswerSpace {
  const next = { ...space };
  const isMin = key.endsWith("min");
  const other = key.startsWith("x") ? (isMin ? "x_max" : "x_min") : isMin ? "y_max" : "y_min";
  let v = clamp(space[key] + delta, -AXIS_LIMIT, AXIS_LIMIT);
  if (isMin) v = Math.min(v, space[other] - 1);
  else v = Math.max(v, space[other] + 1);
  next[key] = v;
  return next;
}

/** Adds or removes one column of the value table (the new value continues a whole-number sequence). */
type TableSpace = Extract<AnswerSpace, { kind: "value_table" }>;

export function stepTableColumns(space: TableSpace, delta: number): TableSpace {
  const n = clamp(space.values.length + delta, MIN_TABLE_COLUMNS, MAX_TABLE_COLUMNS);
  if (n === space.values.length) return space;
  if (n < space.values.length) return { ...space, values: space.values.slice(0, n) };
  const values = space.values.slice();
  while (values.length < n) {
    const last = values[values.length - 1] ?? "";
    values.push(/^-?\d+$/.test(last) ? String(Number(last) + 1) : "");
  }
  return { ...space, values };
}

/** Compact Hungarian description for the toolbar button, e.g. "6 sor", "Négyzetrács, közepes". */
export function answerSummary(space: AnswerSpace): string {
  const a = hu.editor.answer;
  switch (space.kind) {
    case "none":
      return a.kinds.none;
    case "lines":
      return a.rows(space.count);
    case "grid":
    case "blank": {
      const id = presetOf(space.height_mm);
      return `${a.kinds[space.kind]}, ${id ? a.presets[id].toLowerCase() : a.mm(space.height_mm)}`;
    }
    default:
      return a.kinds[space.kind];
  }
}
