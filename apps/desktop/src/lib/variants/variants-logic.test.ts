import { describe, expect, it } from "vitest";

import type { SheetItem } from "../bindings/SheetItem";
import { blankItem } from "../editor/sheet-logic";
import {
  canRedo,
  current,
  isOnVariant,
  pushVariant,
  redo,
  removeVariant,
  revert,
  selectVariant,
  shownItem,
  startTrack,
  stepVariant,
  updateCurrentItem,
  withId,
  type VariantEntry,
} from "./variants-logic";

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

  it("generating a new variant after reverting preserves earlier variants instead of dropping them", () => {
    let t = startTrack(item("orig"), "numbers_only", entry("v1"));
    t = revert(t);
    t = pushVariant(t, "story_and_numbers", entry("variant-2", true));
    expect(canRedo(t)).toBe(false);
    expect(t.variants).toHaveLength(2);
    expect(t.cursor).toBe(1);
    expect(t.mode).toBe("story_and_numbers");
    expect(current(t)?.staticFigureWarning).toBe(true);
    expect(t.original.points).toBe(4);
  });

  it("supports switching freely across original and arbitrarily many generated variants", () => {
    let t = startTrack(item("orig"), "numbers_only", entry("v1"));
    t = pushVariant(t, "numbers_only", entry("v22"));
    t = pushVariant(t, "numbers_only", entry("v333"));
    t = pushVariant(t, "numbers_only", entry("v4444"));
    expect(t.variants).toHaveLength(4);
    expect(t.cursor).toBe(3);

    // Jump directly back to 1st variant, then 2nd, then original, then step forward
    t = selectVariant(t, 0);
    expect(shownItem(t).points).toBe(2);
    t = stepVariant(t, 1);
    expect(t.cursor).toBe(1);
    expect(shownItem(t).points).toBe(3);
    t = selectVariant(t, -1);
    expect(shownItem(t).points).toBe(4);
    t = stepVariant(t, 1);
    expect(t.cursor).toBe(0);
  });

  it("syncs manual edits before switching and removes unwanted variants cleanly", () => {
    let t = startTrack(item("orig"), "numbers_only", entry("v1"));
    t = pushVariant(t, "numbers_only", entry("v22"));
    t = updateCurrentItem(t, { ...shownItem(t), points: 99 });
    t = selectVariant(t, 0);
    t = selectVariant(t, 1);
    expect(shownItem(t).points).toBe(99);

    const afterRemove = removeVariant(t, 1);
    expect(afterRemove).not.toBeNull();
    expect(afterRemove!.variants).toHaveLength(1);
    expect(afterRemove!.cursor).toBe(0);
    expect(removeVariant(afterRemove!, 0)).toBeNull();
  });

  it("keeps the sheet item id", () => {
    expect(withId({ ...item("x"), id: "other" }, "item-1").id).toBe("item-1");
  });
});
