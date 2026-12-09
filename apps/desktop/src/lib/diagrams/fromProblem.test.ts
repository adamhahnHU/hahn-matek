import { describe, expect, it } from "vitest";

import { defaultSpec } from "./model";
import { fiveNumber, switchChartType, type ChartSpecT } from "./forms";
import { applyProblemData, findProblemData, fitsChart } from "./fromProblem";

const chart = () => defaultSpec("chart") as ChartSpecT;
const t = (text: string) => ({ type: "text", text });
const m = (latex: string) => ({ type: "mathInline", attrs: { latex } });
const p = (...content: unknown[]) => ({ type: "paragraph", content });
const cell = (s: string, header = false) => ({
  type: header ? "tableHeader" : "tableCell",
  content: [p(t(s))],
});
const row = (cells: string[], header = false) => ({
  type: "tableRow",
  content: cells.map((c) => cell(c, header)),
});
const table = (...rows: string[][]) => ({
  type: "table",
  content: rows.map((r, i) => row(r, i === 0)),
});
const doc = (...content: unknown[]) => ({ type: "doc", content });

describe("Adatok a feladatból", () => {
  it("reads a frequency table laid out across", () => {
    const d = findProblemData(
      doc(
        p(t("Egy osztály dolgozatának eredményei:")),
        table(
          ["Érdemjegy", "1", "2", "3", "4", "5"],
          ["Gyakoriság", "2", "5", "9", "8", "4"],
        ),
      ),
    );
    expect(d).toEqual({
      kind: "table",
      label: "Érdemjegy",
      categories: ["1", "2", "3", "4", "5"],
      series: [{ name: "Gyakoriság", values: [2, 5, 9, 8, 4] }],
    });
  });

  it("reads a table laid out down, with two groups, percentages and decimal commas", () => {
    const d = findProblemData(
      doc(
        table(
          ["Csésze", "nők", "férfiak"],
          ["0", "4", "6"],
          ["1", "9%", "5"],
          ["2", "7,5", "8"],
        ),
      ),
    );
    expect(d).toEqual({
      kind: "table",
      label: "Csésze",
      categories: ["0", "1", "2"],
      series: [
        { name: "nők", values: [4, 9, 7.5] },
        { name: "férfiak", values: [6, 5, 8] },
      ],
    });
  });

  it("falls back to the longest list of numbers, in text or in math", () => {
    expect(
      findProblemData(
        doc(p(t("Adja meg az 1, 1, 2, 2, 3, 3, 3, 5 minta kvartiliseit!"))),
      ),
    ).toEqual({
      kind: "list",
      values: [1, 1, 2, 2, 3, 3, 3, 5],
    });
    expect(
      findProblemData(
        doc(p(t("Az adatok: "), m("2;\\ 4{,}5;\\ 1;\\ 3;\\ 1;\\ 6"))),
      ),
    ).toEqual({
      kind: "list",
      values: [2, 4.5, 1, 3, 1, 6],
    });
    expect(
      findProblemData(doc(p(t("A 2024. évi 3, 5 és 7 pontos feladatok")))),
    ).toBeNull();
    expect(findProblemData(null)).toBeNull();
  });

  it("fills a bar chart with the table, and counts a list into a frequency table", () => {
    const s = chart();
    s.y_max = 3;
    applyProblemData(s, {
      kind: "table",
      label: "",
      categories: ["a", "b"],
      series: [{ name: "x", values: [4, 7] }],
    });
    expect(s.categories).toEqual(["a", "b"]);
    expect(s.series).toEqual([{ name: "x", values: [4, 7] }]);
    expect(s.y_max).toBeUndefined();
    s.x_title = "";
    applyProblemData(s, {
      kind: "table",
      label: "Nap",
      categories: ["a"],
      series: [{ name: "", values: [1] }],
    });
    expect(s.x_title).toBe("Nap");
    applyProblemData(s, { kind: "list", values: [3, 1, 3, 2.5, 3] });
    expect(s.categories).toEqual(["1", "2,5", "3"]);
    expect(s.series[0]!.values).toEqual([1, 1, 3]);
  });

  it("gives a box plot the raw data, spelling out a frequency table", () => {
    const s = switchChartType(chart(), "box_plot");
    const freq = {
      kind: "table" as const,
      label: "",
      categories: ["1", "2", "3"],
      series: [{ name: "", values: [2, 1, 3] }],
    };
    expect(fitsChart(s, freq)).toBe(true);
    applyProblemData(s, freq);
    expect(s.raw).toEqual([1, 1, 2, 3, 3, 3]);
    expect(
      fitsChart(s, {
        kind: "table",
        label: "",
        categories: ["hétfő"],
        series: [{ name: "", values: [2] }],
      }),
    ).toBe(false);
  });

  it("keeps a grouped bar only when the problem has two groups, and caps a pie", () => {
    const g = switchChartType(chart(), "grouped_bar");
    applyProblemData(g, {
      kind: "table",
      label: "",
      categories: ["a", "b"],
      series: [{ name: "", values: [1, 2] }],
    });
    expect(g.chart).toBe("bar");
    const pie = switchChartType(chart(), "pie");
    const many = Array.from({ length: 20 }, (_, i) => String(i));
    applyProblemData(pie, {
      kind: "table",
      label: "",
      categories: many,
      series: [{ name: "", values: many.map(Number) }],
    });
    expect(pie.categories).toHaveLength(12);
  });
});

describe("fiveNumber", () => {
  it("uses the school half-median method (ADR-022 §1)", () => {
    expect(fiveNumber([1, 1, 2, 2, 3, 3, 3, 5])).toEqual([1, 1.5, 2.5, 3, 5]);
    expect(fiveNumber([7, 1, 3, 5, 2, 6, 4])).toEqual([1, 2, 4, 6, 7]);
    expect(fiveNumber([1, 2, 3, 4, 5])).toEqual([1, 1.5, 3, 4.5, 5]);
    expect(fiveNumber([4])).toEqual([4, 4, 4, 4, 4]);
    expect(fiveNumber([])).toBeNull();
  });
});
