/**
 * "Adatok a feladatból": finds chart data in the problem text (plan A.1) — a table of frequencies or a list of
 * numbers — and fills the chart form with it. Pure functions over the stored editor document, so the studio and
 * the tests share them.
 */
import type { ChartSpecT } from "./forms";
import {
  MAX_CATEGORIES,
  MAX_PIE,
  MAX_POINTS,
  MAX_SERIES,
  allowsSeries,
  usesCategories,
} from "./forms";
import { parseHu } from "./num";

/** Data found in the problem: a table (categories × named series) or a plain list of numbers. */
export type ProblemData =
  | {
      kind: "table";
      /** The header of the category labels ("Érdemjegy", "Csésze"), or "". */
      label: string;
      categories: string[];
      series: { name: string; values: number[] }[];
    }
  | { kind: "list"; values: number[] };

interface Node {
  type?: string;
  text?: string;
  attrs?: { latex?: string };
  content?: Node[];
}

/** Turns canonical LaTeX into plain text good enough for reading numbers back (`3{,}5` → `3,5`). */
function mathText(latex: string): string {
  return latex
    .replace(/\{,\}/g, ",")
    .replace(/\\(?:[,;:! ]|quad|qquad)/g, " ")
    .replace(/\\%/g, "%")
    .replace(/[{}]/g, "");
}

function textOf(n: Node): string {
  if (n.type === "text") return n.text ?? "";
  if (n.type === "mathInline" || n.type === "mathDisplay")
    return mathText(n.attrs?.latex ?? "");
  if (n.type === "hardBreak") return " ";
  return (n.content ?? []).map(textOf).join(" ");
}

/** A table cell read as a number (`25%`, `1 200`, `3,5`), or `null`. */
function cellNumber(cell: string): number | null {
  const t = cell.replace(/%$/, "").replace(/\s+/g, "").trim();
  return t === "" ? null : parseHu(t);
}

function walk(n: Node, visit: (n: Node) => void): void {
  visit(n);
  for (const c of n.content ?? []) walk(c, visit);
}

/** Reads one table: a header row or column of labels, the other cells numbers. */
function readTable(t: Node): ProblemData | null {
  const rows = (t.content ?? []).map((r) =>
    (r.content ?? []).map((c) => textOf(c).replace(/\s+/g, " ").trim()),
  );
  if (rows.length < 2) return null;
  const numeric = (cells: string[]) =>
    cells.length > 0 && cells.every((c) => cellNumber(c) !== null);
  const width = Math.min(...rows.map((r) => r.length));
  if (width < 2) return null;
  // Across: "Érdemjegy | 1 | 2 | 3" over "Gyakoriság | 2 | 5 | 4" — the first row names the categories, each
  // further row (a named series, at most three) is wider than the table is tall.
  const across = rows.slice(1).map((r) => r.slice(1, width));
  const labelled = rows.slice(1).every((r) => cellNumber(r[0] ?? "") === null);
  if (
    width >= 3 &&
    rows.length - 1 <= MAX_SERIES &&
    rows.length < width &&
    labelled &&
    across.every(numeric)
  ) {
    return {
      kind: "table",
      label: rows[0]![0] ?? "",
      categories: rows[0]!.slice(1, width),
      series: rows.slice(1).map((r) => ({
        name: r[0] ?? "",
        values: r.slice(1, width).map((c) => cellNumber(c)!),
      })),
    };
  }
  // Down: a header row, then one row per category.
  const body = rows.slice(1);
  if (body.length >= 2 && body.every((r) => numeric(r.slice(1, width)))) {
    return {
      kind: "table",
      label: rows[0]![0] ?? "",
      categories: body.map((r) => r[0] ?? ""),
      series: Array.from({ length: width - 1 }, (_, k) => ({
        name: rows[0]![k + 1] ?? "",
        values: body.map((r) => cellNumber(r[k + 1]!)!),
      })),
    };
  }
  return null;
}

/** At least five numbers in a row, separated by semicolons or by a comma and a space (`1; 4; 4` or `1, 4, 4`). */
const LIST = /-?\d+(?:,\d+)?(?:\s*(?:;|,\s)\s*-?\d+(?:,\d+)?){4,}/g;

/** The first table that holds chart data, else the longest list of numbers in a paragraph. */
export function findProblemData(doc: unknown): ProblemData | null {
  if (!doc || typeof doc !== "object") return null;
  let table: ProblemData | null = null;
  let list: number[] = [];
  walk(doc as Node, (n) => {
    if (n.type === "table" && !table) table = readTable(n);
    if (n.type === "paragraph") {
      for (const m of textOf(n).matchAll(LIST)) {
        const values = m[0]
          .split(/\s*(?:;|,\s)\s*/)
          .map((s) => parseHu(s.trim()));
        if (values.every((v) => v !== null) && values.length > list.length)
          list = values as number[];
      }
    }
  });
  if (table) return table;
  return list.length > 0 ? { kind: "list", values: list } : null;
}

/** The values of a frequency table spelled out one by one (`1 | 2` over `3 | 1` → 1, 1, 1, 2), when it is one. */
function expand(d: Extract<ProblemData, { kind: "table" }>): number[] | null {
  const xs = d.categories.map(cellNumber);
  const counts = d.series[0]?.values ?? [];
  if (
    xs.some((x) => x === null) ||
    counts.some((c) => c < 0 || !Number.isInteger(c))
  )
    return null;
  const out: number[] = [];
  xs.forEach((x, i) => {
    for (let k = 0; k < (counts[i] ?? 0); k++) out.push(x!);
  });
  return out.length > 0 && out.length <= 500 ? out : null;
}

/** Counts each distinct value of a list, smallest first: the frequency table of the data. */
function frequencies(
  values: number[],
): Extract<ProblemData, { kind: "table" }> {
  const counts = new Map<number, number>();
  for (const v of values) counts.set(v, (counts.get(v) ?? 0) + 1);
  const keys = [...counts.keys()].sort((a, b) => a - b);
  return {
    kind: "table",
    label: "",
    categories: keys.map((k) => String(k).replace(".", ",")),
    series: [{ name: "", values: keys.map((k) => counts.get(k)!) }],
  };
}

/** Whether `data` can fill a chart of this type. */
export function fitsChart(spec: ChartSpecT, data: ProblemData): boolean {
  if (spec.chart === "box_plot")
    return data.kind === "list" || expand(data) !== null;
  if (spec.chart === "scatter")
    return (
      data.kind === "table" &&
      data.categories.every((c) => cellNumber(c) !== null)
    );
  return usesCategories(spec.chart);
}

/** Fills the chart's data from the problem, keeping its type, titles and look. */
export function applyProblemData(s: ChartSpecT, data: ProblemData): void {
  if (s.chart === "box_plot") {
    const raw = data.kind === "list" ? data.values : expand(data);
    if (raw) {
      s.raw = raw;
      delete s.five_number;
    }
    return;
  }
  const table = data.kind === "table" ? data : frequencies(data.values);
  if (s.chart === "scatter") {
    s.points = table.categories
      .map((c, i): [number, number] => [
        cellNumber(c)!,
        table.series[0]?.values[i] ?? 0,
      ])
      .slice(0, MAX_POINTS);
    delete s.x_min;
    delete s.x_max;
    delete s.x_step;
    delete s.y_min;
    delete s.y_max;
    delete s.y_step;
    return;
  }
  const rows = s.chart === "pie" ? MAX_PIE : MAX_CATEGORIES;
  const series = allowsSeries(s.chart) ? MAX_SERIES : 1;
  s.categories = table.categories.slice(0, rows);
  s.series = table.series
    .slice(0, series)
    .map((x) => ({ name: x.name, values: x.values.slice(0, rows) }));
  if (s.chart === "pie")
    s.series = s.series.map((x) => ({ ...x, values: x.values.map(Math.abs) }));
  if (!s.x_title.trim() && table.label) s.x_title = table.label;
  if (s.chart === "grouped_bar" && s.series.length < 2) s.chart = "bar";
  delete s.fills;
  delete s.y_min;
  delete s.y_max;
  delete s.y_step;
}
