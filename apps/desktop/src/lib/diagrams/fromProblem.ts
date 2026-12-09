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
    .replace(/\\(?:text|mathrm)\{([^{}]*)\}/g, " $1")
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

/**
 * A cell read as a label for the form and the printed chart (INV-01: no LaTeX may reach the teacher): text as it
 * is, the words of `\text{…}`, plain numbers from math; any other formula (`x_i`, `k_i`) is left out.
 */
function labelOf(n: Node): string {
  if (n.type === "text") return n.text ?? "";
  if (n.type === "mathInline" || n.type === "mathDisplay") {
    const t = mathText(
      (n.attrs?.latex ?? "").replace(/\\(?:text|mathrm)\{([^{}]*)\}/g, "$1"),
    );
    return /[\\^_]/.test(t) ? "" : t;
  }
  if (n.type === "hardBreak") return " ";
  return (n.content ?? []).map(labelOf).join(" ");
}

const tidy = (t: string) =>
  t
    .replace(/\(\s*\)/g, "")
    .replace(/\s+/g, " ")
    .replace(/\s+([,;:.)])/g, "$1")
    .replace(/\(\s+/g, "(")
    .trim();

/** A table cell read as a number (`25%`, `1 200`, `3,5`, `−2`, `5 fő`, `12 km`), or `null`. */
function cellNumber(cell: string): number | null {
  const t = cell
    .trim()
    .replace(/(\d)\s*(?:%|\p{L}{1,4}\.?)$/u, "$1")
    .replace(/\s+/g, "");
  return t === "" ? null : parseHu(t);
}

function walk(n: Node, visit: (n: Node) => void): void {
  visit(n);
  for (const c of n.content ?? []) walk(c, visit);
}

type Table = Extract<ProblemData, { kind: "table" }>;

/**
 * Reads one table. Across ("Érdemjegy | 1 | 2 | 3" over "Gyakoriság | 2 | 5 | 4"): the first row names the
 * categories, each further row is a named series (at most three). Down: a header row, then one row per category.
 * A table whose first row is all numbers has no header. Rows longer than the shortest one are cut to it.
 */
function readTable(t: Node): Table | null {
  const cells = (t.content ?? []).map((r) => r.content ?? []);
  const rows = cells.map((r) => r.map((c) => tidy(textOf(c))));
  const labels = cells.map((r) => r.map((c) => tidy(labelOf(c))));
  if (rows.length < 2) return null;
  const width = Math.min(...rows.map((r) => r.length));
  if (width < 2) return null;
  const isNum = (c: string | undefined) => cellNumber(c ?? "") !== null;
  const allNum = (r: string[]) => r.length > 0 && r.every((c) => isNum(c));
  const num = (c: string | undefined) => cellNumber(c ?? "")!;

  if (allNum(rows[0]!.slice(0, width))) {
    // No header: a short, wide table is read across, anything else down.
    if (
      rows.length <= MAX_SERIES + 1 &&
      width > rows.length &&
      rows.every((r) => allNum(r.slice(0, width)))
    ) {
      return {
        kind: "table",
        label: "",
        categories: labels[0]!.slice(0, width),
        series: rows
          .slice(1)
          .map((r) => ({ name: "", values: r.slice(0, width).map(num) })),
      };
    }
    if (rows.every((r) => allNum(r.slice(1, width)))) {
      return {
        kind: "table",
        label: "",
        categories: labels.map((r) => r[0] ?? ""),
        series: Array.from({ length: width - 1 }, (_, k) => ({
          name: "",
          values: rows.map((r) => num(r[k + 1])),
        })),
      };
    }
    return null;
  }

  const body = rows.slice(1);
  const rowsNamed = body.every((r) => !isNum(r[0]));
  const headerNumeric = allNum(rows[0]!.slice(1, width));
  const acrossFits =
    width >= 3 &&
    body.length <= MAX_SERIES &&
    body.every((r) => allNum(r.slice(1, width)));
  // Across when the rows are named series and the header holds the categories: always when those are numbers
  // (grades, values), otherwise only when the table is wider than tall.
  if (acrossFits && rowsNamed && (headerNumeric || rows.length < width)) {
    return {
      kind: "table",
      label: labels[0]![0] ?? "",
      categories: labels[0]!.slice(1, width),
      series: body.map((r, i) => ({
        name: labels[i + 1]![0] ?? "",
        values: r.slice(1, width).map(num),
      })),
    };
  }
  if (body.length >= 2 && body.every((r) => allNum(r.slice(1, width)))) {
    return {
      kind: "table",
      label: labels[0]![0] ?? "",
      categories: labels.slice(1).map((r) => r[0] ?? ""),
      series: Array.from({ length: width - 1 }, (_, k) => ({
        name: labels[0]![k + 1] ?? "",
        values: body.map((r) => num(r[k + 1])),
      })),
    };
  }
  return null;
}

/**
 * At least five numbers in a row, separated by semicolons or by a comma and a space (`1; 4; 4` or `1, 4, 4`). A
 * sign counts only at the start of a number (not `5-3`). `2,5` with no space is one decimal number.
 */
const NUM = String.raw`(?<![\d\p{L}])[-−]?\d+(?:,\d+)?`;
const LIST = new RegExp(String.raw`${NUM}(?:\s*(?:;|,\s)\s*${NUM}){4,}`, "gu");

/** A run of years ("2019, 2020, 2021, …") is a time span, not data. */
const looksLikeYears = (v: number[]) =>
  v.every((x) => Number.isInteger(x) && x >= 1900 && x <= 2100);

/** The first table that holds chart data, else the longest list of numbers in a paragraph. */
export function findProblemData(doc: unknown): ProblemData | null {
  if (!doc || typeof doc !== "object") return null;
  let table: Table | null = null;
  let list: number[] = [];
  walk(doc as Node, (n) => {
    if (n.type === "table" && !table) table = readTable(n);
    if (n.type === "paragraph") {
      for (const m of textOf(n).matchAll(LIST)) {
        const values = m[0]
          .split(/\s*(?:;|,\s)\s*/)
          .map((x) => parseHu(x.trim()));
        if (values.some((v) => v === null)) continue;
        const nums = values as number[];
        if (!looksLikeYears(nums) && nums.length > list.length) list = nums;
      }
    }
  });
  if (table) return table;
  return list.length > 0 ? { kind: "list", values: list } : null;
}

/** Headers that say the numbers are counts ("Gyakoriság", "fő", "db", "tanulók száma"). */
const COUNTS =
  /gyakoris|darab|tanuló|diák|ember|szavazat|(?<!\p{L})(?:fő|db|száma?)(?!\p{L})/iu;

/**
 * The values of a frequency table spelled out one by one (`1 | 2` over `3 | 1` → 1, 1, 1, 2) — only when its
 * header says the numbers are counts; a table of measurements ("Nap | Hőmérséklet") is not one.
 */
function expand(d: Extract<ProblemData, { kind: "table" }>): number[] | null {
  if (!COUNTS.test(d.series[0]?.name ?? "")) return null;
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
  if (spec.chart === "pie") {
    const values = data.kind === "table" ? (data.series[0]?.values ?? []) : [];
    return values.every((v) => v >= 0);
  }
  return usesCategories(spec.chart);
}

/** How many categories (or points) the chart takes from `data`, and how many there are. */
export function takenCount(
  spec: ChartSpecT,
  data: ProblemData,
): { kept: number; total: number } | null {
  if (spec.chart === "box_plot") return null;
  const total =
    data.kind === "table"
      ? data.categories.length
      : frequencies(data.values).categories.length;
  const cap =
    spec.chart === "scatter"
      ? MAX_POINTS
      : spec.chart === "pie"
        ? MAX_PIE
        : MAX_CATEGORIES;
  return { kept: Math.min(total, cap), total };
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
  if (!s.x_title.trim() && table.label) s.x_title = table.label;
  if (s.chart === "grouped_bar" && s.series.length < 2) s.chart = "bar";
  delete s.fills;
  delete s.y_min;
  delete s.y_max;
  delete s.y_step;
}
