/**
 * Answer space under a task (Válaszhely): kinds, defaults, resolution order and the stepper / preset logic of the
 * picker. Pure functions, unit-tested in `answer-space.test.ts`.
 */
import type { AnswerBlock } from "../bindings/AnswerBlock";
import type { AnswerCell } from "../bindings/AnswerCell";
import type { AnswerSpace } from "../bindings/AnswerSpace";
import type { DiagramSpec } from "../bindings/DiagramSpec";
import { defaultSpec } from "../diagrams/model";
import { hu } from "../i18n/hu";

export type AnswerKind = AnswerSpace["kind"];

/** Order of the tiles in the picker. */
export const ANSWER_KINDS: AnswerKind[] = ["none", "lines", "grid", "blank", "coordinate", "value_table", "short_answer"];
/** Second row of tiles: structured spaces with an answer key (ADR-027). */
export const STRUCTURED_KINDS: AnswerKind[] = ["figure", "table", "box_plot_template", "choice", "true_false"];
export const ALL_KINDS: AnswerKind[] = [...ANSWER_KINDS, ...STRUCTURED_KINDS];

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

/** What the picker knows about the task (used to start a new space sensibly). */
export interface SpaceContext {
  /** Number of statements / sub-parts found in the task text (0 = none found). */
  statements?: number;
}

/** A sensible starting value for each kind. */
export function defaultSpace(kind: AnswerKind, ctx: SpaceContext = {}): AnswerSpace {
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
    case "choice":
      return { kind: "choice", label: null, key: null };
    case "true_false":
      return { kind: "true_false", count: ctx.statements && ctx.statements > 0 ? clamp(ctx.statements, MIN_STATEMENTS, MAX_STATEMENTS) : 4, key: null };
    case "table":
      return {
        kind: "table",
        header_row: true,
        header_col: true,
        cells: [
          [given("x"), given("-1"), given("0"), given("1")],
          [given("f(x)"), blankCell(), blankCell(), blankCell()],
        ],
      };
    case "box_plot_template":
      return { kind: "box_plot_template", min: 0, max: 10, step: 1, key: null };
    case "figure":
      return { kind: "figure", spec: figurePresetSpec("venn2"), solution_spec: null, width_mm: null };
  }
}

/** Switching kind keeps the current setting when the kind is the same, otherwise starts from the kind's default. */
export function switchKind(current: AnswerSpace | null, kind: AnswerKind, ctx: SpaceContext = {}): AnswerSpace {
  return current && current.kind === kind ? current : defaultSpace(kind, ctx);
}

/**
 * Whether a structured space carries an answer key for the solution sheet (mirrors `AnswerSpace::has_key` in Rust).
 * Kinds without a key return `null`.
 */
export function hasKey(space: AnswerSpace): boolean | null {
  switch (space.kind) {
    case "choice":
      return !!space.key && space.key.trim() !== "";
    case "true_false":
      return !!space.key && space.key.length > 0;
    case "table":
      return space.cells.some((row) => row.some((c) => c.given === null && !!c.key && c.key.trim() !== ""));
    case "box_plot_template":
      return !!space.key && space.key.length === 5;
    case "figure":
      return space.solution_spec !== null;
    default:
      return null;
  }
}

/** The task's own answer spaces that carry a filled key (shown on the Modellmegoldás), in sub-part order. */
export function keyedBlocks(blocks: AnswerBlock[] | null | undefined): AnswerBlock[] {
  // One block per slot, the first wins (same rule as print).
  const seen = new Set<number | null>();
  const unique = (blocks ?? []).filter((b) => (seen.has(b.part) ? false : (seen.add(b.part), true)));
  return unique.filter((b) => hasKey(b.space) === true).sort((x, y) => (x.part ?? 1e9) - (y.part ?? 1e9));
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

const lowerFirst = (s: string): string => s.charAt(0).toLowerCase() + s.slice(1);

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
    case "table":
      return `${a.kinds.table}, ${gridRows(space)} × ${gridCols(space)}`;
    case "true_false":
      return a.trueFalseSummary(space.count);
    case "figure": {
      const id = figurePresetOf(space.spec);
      return id ? `${a.kinds.figure}: ${lowerFirst(a.figurePresets[id])}` : a.kinds.figure;
    }
    default:
      return a.kinds[space.kind];
  }
}

// ---------------------------------------------------------------- Betűjel (choice)

/** Letters offered as buttons for the key; any other short text can be typed. */
export const CHOICE_LETTERS = ["A", "B", "C", "D", "E"] as const;

/** Cleans a typed key: trimmed, upper-case, at most 3 characters; empty = no key. */
export function choiceKey(text: string): string | null {
  const t = text.trim().toUpperCase().slice(0, 3);
  return t === "" ? null : t;
}

// ---------------------------------------------------------------- Igaz/Hamis (true / false)

export const MIN_STATEMENTS = 1;
export const MAX_STATEMENTS = 12;

type TrueFalseSpace = Extract<AnswerSpace, { kind: "true_false" }>;

/** Letter of statement `i` (0 → A). */
export const statementLetter = (i: number): string => String.fromCharCode(65 + i);

/** Changes the number of statements; an existing key keeps its first answers and new statements start as "igaz". */
export function stepStatements(space: TrueFalseSpace, delta: number): TrueFalseSpace {
  const count = clamp(space.count + delta, MIN_STATEMENTS, MAX_STATEMENTS);
  if (count === space.count) return space;
  if (!space.key) return { ...space, count };
  const key = space.key.slice(0, count);
  while (key.length < count) key.push(true);
  return { ...space, count, key };
}

/** Sets the answer of one statement; the first answer given starts the key with every statement "igaz". */
export function setStatement(space: TrueFalseSpace, i: number, value: boolean): TrueFalseSpace {
  if (i < 0 || i >= space.count) return space;
  const key = space.key ? space.key.slice(0, space.count) : [];
  while (key.length < space.count) key.push(true);
  key[i] = value;
  return { ...space, key };
}

// ---------------------------------------------------------------- Táblázat (fill-in table)

export const MIN_GRID = 1;
export const MAX_GRID = 12;

type GridSpace = Extract<AnswerSpace, { kind: "table" }>;

export function given(value: string): AnswerCell {
  return { given: value, key: null };
}

export function blankCell(key: string | null = null): AnswerCell {
  return { given: null, key };
}

export const gridRows = (t: GridSpace): number => t.cells.length;
export const gridCols = (t: GridSpace): number => t.cells[0]?.length ?? 0;

/** Adds a row at the end: a given (empty) label cell in the header column, blank cells elsewhere (at most 12). */
export function addGridRow(t: GridSpace): GridSpace {
  if (gridRows(t) >= MAX_GRID) return t;
  const row = Array.from({ length: Math.max(1, gridCols(t)) }, (_, c) => (c === 0 && t.header_col ? given("") : blankCell()));
  return { ...t, cells: [...t.cells, row] };
}

/** Removes the last row (at least one stays). */
export function removeGridRow(t: GridSpace): GridSpace {
  if (gridRows(t) <= MIN_GRID) return t;
  return { ...t, cells: t.cells.slice(0, -1) };
}

/** Adds a column at the end: a given (empty) header cell in the header row, blank cells elsewhere (at most 12). */
export function addGridCol(t: GridSpace): GridSpace {
  if (gridCols(t) >= MAX_GRID) return t;
  return { ...t, cells: t.cells.map((row, r) => [...row, r === 0 && t.header_row ? given("") : blankCell()]) };
}

/** Removes the last column (at least one stays). */
export function removeGridCol(t: GridSpace): GridSpace {
  if (gridCols(t) <= MIN_GRID) return t;
  return { ...t, cells: t.cells.map((row) => row.slice(0, -1)) };
}

/**
 * Switches a cell between *adott* (printed) and *kitöltendő* (left empty for the student). The value travels with
 * it: a given value becomes the key of the blank cell and back.
 */
export function toggleGridCell(t: GridSpace, r: number, c: number): GridSpace {
  const cell = t.cells[r]?.[c];
  if (!cell) return t;
  const next = cell.given !== null ? blankCell(cell.given === "" ? null : cell.given) : given(cell.key ?? "");
  return setCellAt(t, r, c, next);
}

/** Types a value into a cell: the printed value of a given cell, the key of a blank cell (empty = no key). */
export function setGridValue(t: GridSpace, r: number, c: number, value: string): GridSpace {
  const cell = t.cells[r]?.[c];
  if (!cell) return t;
  return setCellAt(t, r, c, cell.given !== null ? given(value) : blankCell(value.trim() === "" ? null : value));
}

function setCellAt(t: GridSpace, r: number, c: number, cell: AnswerCell): GridSpace {
  return { ...t, cells: t.cells.map((row, i) => (i === r ? row.map((x, j) => (j === c ? cell : x)) : row)) };
}

// ---------------------------------------------------------------- Doboz-ábra (box plot template)

type BoxSpace = Extract<AnswerSpace, { kind: "box_plot_template" }>;

/** Most tick steps the axis may have (keeps the printed axis readable). */
export const MAX_BOX_TICKS = 40;

/** What is wrong with an axis setting, if anything. */
export function boxAxisProblem(min: number, max: number, step: number): "order" | "step" | "ticks" | null {
  if (!(Number.isFinite(min) && Number.isFinite(max)) || min >= max) return "order";
  if (!(Number.isFinite(step) && step > 0)) return "step";
  if ((max - min) / step > MAX_BOX_TICKS) return "ticks";
  return null;
}

/**
 * Reads the five key fields (Minimum … Maximum). All empty = no key; some empty = incomplete; the values must be in
 * non-decreasing order and lie on the axis.
 */
export function boxKeyFrom(values: (number | null)[], space: BoxSpace): { key: number[] | null; problem: "incomplete" | "order" | "range" | null } {
  if (values.every((v) => v === null)) return { key: null, problem: null };
  if (values.length !== 5 || values.some((v) => v === null)) return { key: null, problem: "incomplete" };
  const key = values as number[];
  for (let i = 1; i < 5; i++) if (key[i]! < key[i - 1]!) return { key: null, problem: "order" };
  if (key[0]! < space.min || key[4]! > space.max) return { key: null, problem: "range" };
  return { key, problem: null };
}

/** Tick values of the axis, `min` to `max` every `step` (empty for an invalid axis). */
export function boxTicks(min: number, max: number, step: number): number[] {
  if (boxAxisProblem(min, max, step)) return [];
  const n = Math.floor((max - min) / step + 1e-9);
  return Array.from({ length: n + 1 }, (_, i) => Math.round((min + i * step) * 1e9) / 1e9);
}

// ---------------------------------------------------------------- Ábra (figure work area)

export const FIGURE_PRESETS = ["venn2", "venn3", "number_line", "coordinate", "graph", "chart"] as const;
export type FigurePresetId = (typeof FIGURE_PRESETS)[number];

/** Print width when the teacher sets none (same as a figure in the task text). */
export const FIGURE_DEFAULT_MM = 70;
export const FIGURE_MIN_MM = 30;
export const FIGURE_MAX_MM = 170;

/** The blank figure of a preset: the kind's default drawing with everything the student should draw removed. */
export function figurePresetSpec(id: FigurePresetId): DiagramSpec {
  switch (id) {
    case "venn2":
    case "venn3": {
      const s = defaultSpec("venn") as Extract<DiagramSpec, { kind: "venn" }>;
      return { ...s, set_count: id === "venn2" ? 2 : 3, shaded: [], region_texts: {} };
    }
    case "number_line": {
      const s = defaultSpec("number_line") as Extract<DiagramSpec, { kind: "number_line" }>;
      return { ...s, intervals: [], points: [], blank: "axis_only" };
    }
    case "coordinate": {
      const s = defaultSpec("coordinate") as Extract<DiagramSpec, { kind: "coordinate" }>;
      return { ...s, functions: [], points: [] };
    }
    case "graph": {
      const s = defaultSpec("graph") as Extract<DiagramSpec, { kind: "graph" }>;
      return { ...s, blank: "vertices_only" };
    }
    case "chart": {
      const s = defaultSpec("chart") as Extract<DiagramSpec, { kind: "chart" }>;
      return { ...s, blank: "axes_only" };
    }
  }
}

/** The preset a figure still matches exactly (`null` once the teacher changed it in the Diagram Studio). */
export function figurePresetOf(spec: DiagramSpec): FigurePresetId | null {
  const json = JSON.stringify(spec);
  return FIGURE_PRESETS.find((id) => JSON.stringify(figurePresetSpec(id)) === json) ?? null;
}

/**
 * Where the solution drawing starts: a copy of the blank figure with its "student draws" switch turned off, so the
 * teacher sees the intervals / edges / bars they add.
 */
export function solutionStart(spec: DiagramSpec): DiagramSpec {
  const copy = JSON.parse(JSON.stringify(spec)) as DiagramSpec; // also unwraps reactive state
  if ("blank" in copy && copy.blank !== undefined) (copy as { blank: string }).blank = "none";
  return copy;
}

/** Steps the print width by 10 mm within 30–170 mm (from the default width when none is set). */
export function stepFigureWidth(width: number | null, delta: number): number {
  return clamp((width ?? FIGURE_DEFAULT_MM) + delta * 10, FIGURE_MIN_MM, FIGURE_MAX_MM);
}
