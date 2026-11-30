import { describe, expect, it } from "vitest";

import type { HeaderLayout } from "../bindings/HeaderLayout";
import {
  addCell,
  addRow,
  canMove,
  changeKind,
  copyName,
  effectiveLayout,
  findCell,
  layoutFromLegacyFields,
  moveCell,
  moveCellTo,
  moveRow,
  newBlankType,
  newTypeId,
  removeCell,
  resolveDocType,
  setAboveTitle,
  setWidth,
  suggestFileCode,
  updateCell,
  usesDate,
} from "./header-logic";
import { cellView, rowModels, scoreColumns, type HeaderCtx } from "./header-view";
import { defaultPrintPrefs } from "./print-logic";

const base = (): HeaderLayout => structuredClone(defaultPrintPrefs().doc_types[0]!.header);
const ids = (l: HeaderLayout) => l.rows.map((r) => r.cells.map((c) => c.id));

describe("header layout operations", () => {
  it("adds a cell with the kind's defaults and a unique id", () => {
    const { layout, id } = addCell(base(), 0, "name");
    expect(id).not.toBeNull();
    expect(findCell(layout, id)?.cell).toMatchObject({ kind: "name", label: "Név:", style: "line", width: 6 });
    expect(new Set(layout.rows.flatMap((r) => r.cells.map((c) => c.id))).size).toBe(layout.rows.flatMap((r) => r.cells).length);
  });

  it("refuses a seventh cell in a row and a second score table", () => {
    let l = base();
    for (let i = 0; i < 6; i++) l = addCell(l, 0, "custom").layout;
    expect(l.rows[0]!.cells).toHaveLength(6);
    expect(addCell(l, 0, "custom").id).toBeNull();
    const t = addRow(base(), "score_table");
    expect(addCell(t.layout, 0, "score_table").id).toBeNull();
    expect(addRow(t.layout, "score_table").layout.rows.length).toBeLessThanOrEqual(6);
  });

  it("resizes within 1..12", () => {
    const l = base();
    const id = l.rows[0]!.cells[0]!.id;
    expect(findCell(setWidth(l, id, 99), id)?.cell.width).toBe(12);
    expect(findCell(setWidth(l, id, -3), id)?.cell.width).toBe(1);
    expect(findCell(setWidth(l, id, 5.4), id)?.cell.width).toBe(5);
  });

  it("renames and keeps a custom label when the kind changes", () => {
    let l = base();
    const id = l.rows[0]!.cells[0]!.id;
    l = changeKind(l, id, "teacher");
    expect(findCell(l, id)?.cell.label).toBe("Tanár:");
    l = updateCell(l, id, { label: "Szaktanár:" });
    l = changeKind(l, id, "school");
    expect(findCell(l, id)?.cell.label).toBe("Szaktanár:");
  });

  it("removes cells and drops the row when it empties", () => {
    let l = base();
    const rows = l.rows.length;
    for (const c of [...l.rows[1]!.cells]) l = removeCell(l, c.id);
    expect(l.rows).toHaveLength(rows - 1);
  });

  it("moves cells left / right / between rows", () => {
    const l = base();
    const [a, b] = l.rows[0]!.cells;
    const swapped = moveCell(l, a!.id, "right");
    expect(ids(swapped)[0]!.slice(0, 2)).toEqual([b!.id, a!.id]);
    expect(canMove(l, a!.id, "left")).toBe(false);
    const down = moveCell(l, a!.id, "down");
    expect(down.rows[1]!.cells.some((c) => c.id === a!.id)).toBe(true);
    // the only cell of the last row cannot open a new row
    const solo = addRow(l, "custom");
    expect(canMove(solo.layout, solo.id!, "down")).toBe(false);
  });

  it("drag and drop reorders inside a row and across rows", () => {
    const l = base();
    const first = l.rows[0]!.cells[0]!.id;
    const inRow = moveCellTo(l, first, 0, 3);
    expect(inRow.rows[0]!.cells.at(-1)!.id).toBe(first);
    const across = moveCellTo(l, first, 1, 0);
    expect(across.rows[1]!.cells[0]!.id).toBe(first);
    expect(moveCellTo(l, first, 0, 0)).toBe(l);
  });

  it("moves rows among the rows on the same side of the title", () => {
    let l = base();
    expect(moveRow(l, 0, -1)).toBe(l);
    const [r0] = l.rows;
    l = moveRow(l, 0, 1);
    expect(l.rows[1]).toEqual(r0);
    l = setAboveTitle(l, 1, true);
    expect(l.rows[1]!.above_title).toBe(true);
  });

  it("knows whether the date cell prints the sheet date", () => {
    const l = base();
    expect(usesDate(l)).toBe(true);
    const date = l.rows.flatMap((r) => r.cells).find((c) => c.kind === "date")!;
    expect(usesDate(updateCell(l, date.id, { text: "2026. május 1." }))).toBe(false);
  });
});

describe("legacy header fields", () => {
  it("become rows of three equal columns, padded with spacers", () => {
    const l = layoutFromLegacyFields(["name", "class", "date", "group", "score"]);
    expect(l.rows).toHaveLength(2);
    expect(l.rows[0]!.cells.map((c) => c.kind)).toEqual(["name", "class", "date"]);
    expect(l.rows[1]!.cells.map((c) => c.kind)).toEqual(["group", "score", "spacer"]);
    expect(l.rows[0]!.cells.every((c) => c.width === 4)).toBe(true);
    expect(l.rows[1]!.cells[1]).toMatchObject({ style: "line", label: "Elért pontszám:" });
  });

  it("ignores duplicates and keeps a single row of two without padding", () => {
    const l = layoutFromLegacyFields(["date", "date", "total_points"]);
    expect(l.rows).toHaveLength(1);
    expect(l.rows[0]!.cells).toHaveLength(2);
  });
});

describe("document types", () => {
  it("resolves an unknown id to the first type", () => {
    const p = defaultPrintPrefs();
    expect(resolveDocType(p, "gyakorlo").id).toBe("gyakorlo");
    expect(resolveDocType(p, "torolt-1234").id).toBe(p.doc_types[0]!.id);
    expect(effectiveLayout(null, p, "torolt-1234")).toBe(p.doc_types[0]!.header);
    const own = base();
    expect(effectiveLayout(own, p, "gyakorlo")).toBe(own);
  });

  it("generates stable unique ids, file codes and copy names", () => {
    const id = newTypeId("Röpdolgozat 2", ["x"], () => 0.5);
    expect(id).toBe("ropdolgozat-2-iiii");
    expect(suggestFileCode("Nagy témazáró")).toBe("NT");
    expect(suggestFileCode("Röpdolgozat")).toBe("RO");
    expect(copyName("Másolat –", "A", ["Másolat – A"])).toBe("Másolat – A (2)");
    const t = newBlankType("Szóbeli", ["x"]);
    expect(t.builtin).toBe(false);
    expect(t.header.rows[0]!.cells.map((c) => c.kind)).toEqual(["name", "class", "score"]);
  });
});

const ctx = (o: Partial<HeaderCtx> = {}): HeaderCtx => ({
  title: "T",
  subtitle: "",
  date: "",
  group: "A",
  total: 30,
  timeMinutes: 45,
  school: "",
  teacher: "",
  tasks: [
    { number: 1, points: 10 },
    { number: 2, points: null },
  ],
  ...o,
});

describe("header cell views", () => {
  it("fills automatic values, suffixes and drops what has nothing to print", () => {
    const l = base();
    const cells = Object.fromEntries(l.rows.flatMap((r) => r.cells).map((c) => [c.kind, c]));
    expect(cellView(cells.score!, ctx())).toMatchObject({ style: "box", suffix: "/ 30 pont" });
    expect(cellView(cells.group!, ctx())).toMatchObject({ value: "A", strong: true });
    expect(cellView(cells.group!, ctx({ group: null }))).toEqual({ type: "empty" });
    expect(cellView(cells.grade!, ctx())).toMatchObject({ square: true });
    expect(cellView(cells.date!, ctx({ date: "2026. május 1." }))).toMatchObject({ value: "2026. május 1." });
  });

  it("turns an empty text cell into a blank line and prefers fixed text", () => {
    const l = base();
    const g = l.rows[1]!.cells[0]!;
    const time = { ...g, kind: "time" as const, style: "text" as const, label: "Munkaidő:" };
    expect(cellView(time, ctx())).toMatchObject({ value: "45 perc", style: "text" });
    expect(cellView(time, ctx({ timeMinutes: 0 }))).toMatchObject({ value: null, style: "line" });
    expect(cellView({ ...time, text: "20 perc" }, ctx())).toMatchObject({ value: "20 perc" });
  });

  it("drops rows without output and chunks the score table", () => {
    const l = base();
    const solo = { ...l, rows: [{ above_title: false, cells: [{ ...l.rows[1]!.cells[0]!, kind: "group" as const }] }] };
    expect(rowModels(solo, ctx({ group: null })).below).toHaveLength(0);
    expect(rowModels(solo, ctx({ group: null }), true).below).toHaveLength(1);
    const many = ctx({ tasks: Array.from({ length: 16 }, (_, i) => ({ number: i + 1, points: 1 })) });
    const cols = scoreColumns(many);
    expect(cols.map((c) => c.length)).toEqual([15, 2]);
    expect(cols[1]!.at(-1)).toEqual({ head: "Össz.", max: "30" });
    expect(scoreColumns(ctx())[0]![1]).toEqual({ head: "2.", max: "–" });
  });
});
