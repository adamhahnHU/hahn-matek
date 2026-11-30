import { describe, expect, it } from "vitest";

import type { SheetItem } from "../bindings/SheetItem";
import { blankItem } from "../editor/sheet-logic";
import { canRedo, current, isOnVariant, pushVariant, redo, revert, shownItem, startTrack, withId, type VariantEntry } from "./variants-logic";

const item = (tag: string): SheetItem => ({ ...blankItem(), id: "item-1", points: tag.length });
const entry = (tag: string, staticFigureWarning = false): VariantEntry => ({ item: item(tag), diagramsUpdated: false, staticFigureWarning });

describe("variant tracks", () => {
  it("starts on the first variant and remembers the original", () => {
    const t = startTrack(item("orig"), "numbers_only", entry("v1"));
    expect(isOnVariant(t)).toBe(true);
    expect(shownItem(t).points).toBe(2);
    expect(t.original.points).toBe(4);
  });

  it("revert shows the original and parks the variant for redo", () => {
    const t = revert(startTrack(item("orig"), "numbers_only", entry("v1")));
    expect(isOnVariant(t)).toBe(false);
    expect(shownItem(t).points).toBe(4);
    expect(canRedo(t)).toBe(true);
    const back = redo(t);
    expect(shownItem(back).points).toBe(2);
    expect(canRedo(back)).toBe(false);
  });

  it("revert and redo are no-ops when there is nothing to do", () => {
    const t = startTrack(item("orig"), "numbers_only", entry("v1"));
    expect(redo(t)).toBe(t);
    const r = revert(t);
    expect(revert(r)).toBe(r);
  });

  it("a new variant (Még egyet) drops the parked redo and keeps the mode", () => {
    let t = startTrack(item("orig"), "numbers_only", entry("v1"));
    t = revert(t);
    t = pushVariant(t, "story_and_numbers", entry("variant-2", true));
    expect(canRedo(t)).toBe(false);
    expect(t.variants).toHaveLength(1);
    expect(t.mode).toBe("story_and_numbers");
    expect(current(t)?.staticFigureWarning).toBe(true);
    expect(t.original.points).toBe(4);
  });

  it("Még egyet while on a variant keeps the earlier variants for stepping back", () => {
    const t = pushVariant(startTrack(item("orig"), "numbers_only", entry("v1")), "numbers_only", entry("variant-2"));
    expect(t.variants).toHaveLength(2);
    expect(t.cursor).toBe(1);
    expect(shownItem(revert(t)).points).toBe(4);
  });

  it("keeps the sheet item id", () => {
    expect(withId({ ...item("x"), id: "other" }, "item-1").id).toBe("item-1");
  });
});
