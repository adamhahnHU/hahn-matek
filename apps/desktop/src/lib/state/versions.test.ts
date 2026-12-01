import { beforeEach, describe, expect, it } from "vitest";

import type { SheetItem } from "../bindings/SheetItem";
import { blankItem, newWorksheet } from "../editor/sheet-logic";
import { sheet } from "./sheet.svelte";

function task(points: number): SheetItem {
  return { ...blankItem(), points };
}

/** Pretends the generator answered: one partner per source item. */
function partners(source: SheetItem[]): SheetItem[] {
  return source.map((s) => ({ ...blankItem(), points: s.points, pair_id: s.id, verification: { status: "verified", reasons_hu: [], attempts: 1, family: null } }));
}

beforeEach(async () => {
  await sheet.newSheet();
  sheet.ws = newWorksheet();
  sheet.tab = 0;
});

describe("versions on the sheet", () => {
  it("starts with one unlabelled version", () => {
    expect(sheet.groups).toHaveLength(1);
    expect(sheet.label(0)).toBeNull();
  });

  it("labels the versions A, B, C by position once there are two or more", () => {
    sheet.addEmptyVersion();
    sheet.addEmptyVersion();
    expect([0, 1, 2].map((i) => sheet.label(i))).toEqual(["A", "B", "C"]);
    expect(sheet.tab).toBe(2);
  });

  it("adds a generated version after the source, keeps pairs aligned and records the parity", () => {
    sheet.groups[0]!.items = [task(3), task(5)];
    const src = sheet.items(0);
    const idx = sheet.addGeneratedVersion(0, partners([...src].reverse()), { balanced: true, score_a: 4, score_b: 4, outliers: [] });
    expect(idx).toBe(1);
    expect(sheet.isGenerated(1)).toBe(true);
    expect(sheet.items(1).map((i) => i.pair_id)).toEqual(src.map((i) => i.id));
    expect(sheet.parity[sheet.groups[1]!.id]?.balanced).toBe(true);
    expect(sheet.total(1)).toBe(8);
  });

  it("drops the partner of a replaced source task and remembers why", () => {
    sheet.groups[0]!.items = [task(3), task(5)];
    sheet.addGeneratedVersion(0, partners(sheet.items(0)), null);
    const first = sheet.items(0)[0]!;
    expect(sheet.replaceItem(0, first.id, { ...first, points: 9 })).toBe(true);
    expect(sheet.items(1)).toHaveLength(1);
    expect(sheet.stalePairs[first.id]).toBe(true);
    expect(sheet.pairIn(1, first.id)).toBeUndefined();
  });

  it("keeps generated versions in the source order after a reorder", () => {
    sheet.groups[0]!.items = [task(1), task(2), task(3)];
    sheet.addGeneratedVersion(0, partners(sheet.items(0)), null);
    const [a, b, c] = sheet.items(0).map((i) => i.id);
    sheet.move(0, c!, -1);
    expect(sheet.items(0).map((i) => i.id)).toEqual([a, c, b]);
    expect(sheet.items(1).map((i) => i.pair_id)).toEqual([a, c, b]);
  });

  it("deletes a version, shows its neighbour and frees versions generated from it", () => {
    sheet.groups[0]!.items = [task(1)];
    sheet.addGeneratedVersion(0, partners(sheet.items(0)), null);
    sheet.addEmptyVersion();
    expect(sheet.removeVersion(0)).toBe(true);
    expect(sheet.groups).toHaveLength(2);
    expect(sheet.isGenerated(0)).toBe(false);
    expect(sheet.tab).toBe(0);
    expect(sheet.label(0)).toBe("A");
  });

  it("never deletes the last version", () => {
    expect(sheet.removeVersion(0)).toBe(false);
    expect(sheet.groups).toHaveLength(1);
  });

  it("sends new bank tasks to the shown version", () => {
    sheet.addEmptyVersion();
    sheet.addBlank();
    expect(sheet.items(1)).toHaveLength(1);
    expect(sheet.items(0)).toHaveLength(0);
    expect(sheet.itemCount).toBe(1);
  });

  it("stores a per-task answer space and falls back to the sheet default", () => {
    sheet.groups[0]!.items = [task(1)];
    const id = sheet.items(0)[0]!.id;
    expect(sheet.items(0)[0]!.answers).toBeNull();
    sheet.setAnswer(0, id, { kind: "grid", height_mm: 30 });
    expect(sheet.items(0)[0]!.answers).toEqual([{ part: null, space: { kind: "grid", height_mm: 30 } }]);
    sheet.setDefaultAnswer({ kind: "lines", count: 4 });
    expect(sheet.defaultAnswer).toEqual({ kind: "lines", count: 4 });
    sheet.setDefaultAnswer(null);
    expect(sheet.defaultAnswer.kind).toBe("lines");
  });
});
