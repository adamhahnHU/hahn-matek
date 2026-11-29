import { describe, expect, it } from "vitest";

import type { SheetItem } from "../bindings/SheetItem";
import { blankItem } from "../editor/sheet-logic";
import { afterSwap, buildRequest, canSwap, isAuto, mergeSession, newSession, togglePreset, usedOriginIds } from "./composer-logic";

const fill = { beugro: "Beugró", orai_gyakorlo: "Órai", temazaro: "Témazáró", erettsegi_gyakorlo: "Érettségi" };
const withOrigin = (id: number | null): SheetItem => ({ ...blankItem(), origin_problem_id: id });

describe("composer swap pool", () => {
  it("only auto-picked cards of the same sheet can be swapped, and only while the pool lasts", () => {
    const s = newSession("ws-1", ["a", "b"], [10, 11]);
    expect(canSwap(s, "ws-1", "a")).toBe(true);
    expect(canSwap(s, "ws-1", "zzz")).toBe(false);
    expect(canSwap(s, "ws-2", "a")).toBe(false);
    expect(canSwap({ ...s, pool: [] }, "ws-1", "a")).toBe(false);
    expect(isAuto(undefined, "ws-1", "a")).toBe(false);
  });

  it("a swap shrinks the pool to what the backend returned; an empty answer exhausts it", () => {
    const s = newSession("ws-1", ["a"], [10, 11, 12]);
    expect(afterSwap(s, { item: withOrigin(10), backup_pool_ids: [11, 12] }).pool).toEqual([11, 12]);
    expect(afterSwap(s, { item: null, backup_pool_ids: [11] }).pool).toEqual([]);
  });

  it("collects used ids without duplicates or blanks", () => {
    expect(usedOriginIds([withOrigin(1), withOrigin(null), withOrigin(1), withOrigin(7)])).toEqual([1, 7]);
  });

  it("merging onto the same sheet unions ids and pool; another sheet starts fresh", () => {
    const s = newSession("ws-1", ["a"], [1, 2]);
    const m = mergeSession(s, "ws-1", ["b"], [2, 3]);
    expect(m.autoIds).toEqual(["a", "b"]);
    expect(m.pool).toEqual([1, 2, 3]);
    expect(mergeSession(s, "ws-2", ["c"], [9])).toEqual(newSession("ws-2", ["c"], [9]));
  });
});

describe("composer request", () => {
  it("uses the typed text, else the preset sentence, else nothing", () => {
    expect(buildRequest("  másodfokú egyenletek ", "beugro", fill)).toEqual({ request_hu: "másodfokú egyenletek", preset: "beugro" });
    expect(buildRequest("", "temazaro", fill)).toEqual({ request_hu: "Témazáró", preset: "temazaro" });
    expect(buildRequest("   ", null, fill)).toBeNull();
  });

  it("preset chips toggle", () => {
    expect(togglePreset(null, "beugro")).toBe("beugro");
    expect(togglePreset("beugro", "beugro")).toBeNull();
    expect(togglePreset("beugro", "temazaro")).toBe("temazaro");
  });
});
