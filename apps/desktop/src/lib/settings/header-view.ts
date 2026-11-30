/**
 * What each header cell prints (ADR-018 §2/§3) — the TypeScript twin of `hm_export::header`, used by the generic
 * header renderer of the editor and the designer so the screen shows the same cells as the print.
 */
import type { CellStyle } from "../bindings/CellStyle";
import type { HAlign } from "../bindings/HAlign";
import type { HeaderCell } from "../bindings/HeaderCell";
import type { HeaderCellKind } from "../bindings/HeaderCellKind";
import type { HeaderLayout } from "../bindings/HeaderLayout";

export const SCORE_TABLE_CHUNK = 15;

export interface HeaderCtx {
  title: string;
  subtitle: string;
  date: string;
  /** Version letter; `null` = a single version. */
  group: string | null;
  total: number;
  timeMinutes: number;
  school: string;
  teacher: string;
  tasks: { number: number; points: number | null }[];
}

export interface FieldView {
  kind: HeaderCellKind;
  style: CellStyle;
  align: HAlign;
  label: string | null;
  value: string | null;
  strong: boolean;
  suffix: string | null;
  /** A grade in a box is a square. */
  square: boolean;
}

export type CellView = { type: "empty" } | { type: "table" } | ({ type: "field" } & FieldView);

const nonEmpty = (s: string | null | undefined): string | null => {
  const t = (s ?? "").trim();
  return t ? t : null;
};

export function cellView(c: HeaderCell, ctx: HeaderCtx): CellView {
  let strong = false;
  let suffix: string | null = null;
  let auto: string | null = null;
  switch (c.kind) {
    case "spacer":
      return { type: "empty" };
    case "score_table":
      return { type: "table" };
    case "group":
      if (ctx.group == null) return { type: "empty" };
      strong = true;
      auto = ctx.group;
      break;
    case "total_points":
      if (ctx.total === 0) return { type: "empty" };
      strong = true;
      suffix = "pont";
      auto = String(ctx.total);
      break;
    case "score":
      if (ctx.total > 0) suffix = `/ ${ctx.total} pont`;
      break;
    case "date":
      auto = nonEmpty(ctx.date);
      break;
    case "time":
      auto = ctx.timeMinutes > 0 ? `${ctx.timeMinutes} perc` : null;
      break;
    case "school":
      auto = nonEmpty(ctx.school);
      break;
    case "teacher":
      auto = nonEmpty(ctx.teacher);
      break;
    default:
      break;
  }
  const fixed = nonEmpty(c.text);
  let value = auto;
  if (fixed != null) {
    value = fixed;
    if (c.kind !== "group") strong = false;
  }
  // A text cell with nothing after its label becomes a blank to fill in.
  const style: CellStyle = c.style === "text" && value == null && suffix == null ? "line" : c.style;
  return {
    type: "field",
    kind: c.kind,
    style,
    align: c.align,
    label: nonEmpty(c.label),
    value,
    strong,
    suffix,
    square: style === "box" && c.kind === "grade",
  };
}

export interface RowModel {
  /** Index in `layout.rows`. */
  index: number;
  above: boolean;
  cells: { cell: HeaderCell; view: CellView }[];
}

/** Rows to draw, split into the ones above and below the title. `keepEmpty` (designer) keeps rows without output. */
export function rowModels(layout: HeaderLayout, ctx: HeaderCtx, keepEmpty = false): { above: RowModel[]; below: RowModel[] } {
  const rows: RowModel[] = layout.rows
    .map((r, index) => ({ index, above: r.above_title, cells: r.cells.map((cell) => ({ cell, view: cellView(cell, ctx) })) }))
    .filter((r) => keepEmpty || r.cells.some((c) => c.view.type !== "empty"));
  return { above: rows.filter((r) => r.above), below: rows.filter((r) => !r.above) };
}

/** Score-table columns `(heading, max)` incl. the `Össz.` column, chunked like the print. */
export function scoreColumns(ctx: HeaderCtx): { head: string; max: string }[][] {
  const cols = ctx.tasks.map((t) => ({ head: `${t.number}.`, max: t.points == null ? "–" : String(t.points) }));
  cols.push({ head: "Össz.", max: ctx.total > 0 ? String(ctx.total) : "–" });
  const out: { head: string; max: string }[][] = [];
  for (let i = 0; i < cols.length; i += SCORE_TABLE_CHUNK) out.push(cols.slice(i, i + SCORE_TABLE_CHUNK));
  return out;
}

export function titleMm(size: "small" | "medium" | "large"): number {
  const pt = size === "small" ? 13 : size === "large" ? 19 : 16;
  return pt * 0.3528;
}
