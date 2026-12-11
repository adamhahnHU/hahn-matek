import { describe, expect, it } from "vitest";

import { defaultSpec } from "./model";
import { describeProblem } from "./problems";
import { hu } from "../i18n/hu";
import {
  addBranch,
  addLevel,
  canAddBranch,
  canAddLevel,
  coinTwice,
  ballsWithoutReplacement,
  diceSixThrice,
  leafCount,
  levelCount,
  pathName,
  probValue,
  removeLevel,
  removeNode,
  rows,
  setField,
  uniformBranches,
  unbalanced,
} from "./treeForms";

describe("probability tree form helpers", () => {
  it("the default is the coin tossed twice with the product column", () => {
    const s = defaultSpec("tree");
    expect(s).toEqual(coinTwice());
    if (s.kind !== "tree") throw new Error("kind");
    expect(levelCount(s.branches)).toBe(2);
    expect(leafCount(s.branches)).toBe(4);
    expect(s.show_product).toBe(true);
  });

  it("presets have the expected shape", () => {
    expect(leafCount(ballsWithoutReplacement().branches)).toBe(4);
    const dice = diceSixThrice();
    expect(levelCount(dice.branches)).toBe(3);
    expect(leafCount(dice.branches)).toBe(8);
    expect(dice.branches[0]!.prob).toBe("1/6");
  });

  it("lists rows in drawing order with their numbering", () => {
    const r = rows(coinTwice());
    expect(r.map((x) => pathName(x.path))).toEqual(["1.", "1.1.", "1.2.", "2.", "2.1.", "2.2."]);
    expect(r.map((x) => x.depth)).toEqual([1, 2, 2, 1, 2, 2]);
  });

  it("adds a level by repeating the first level under every end", () => {
    const next = addLevel(coinTwice());
    expect(levelCount(next.branches)).toBe(3);
    expect(leafCount(next.branches)).toBe(8);
    expect(next.branches[1]!.children![1]!.children!.map((c) => c.label)).toEqual(["F", "I"]);
    expect(next.branches[1]!.children![1]!.children!.map((c) => c.prob)).toEqual(["0,5", "0,5"]);
  });

  it("removes the last level and keeps the rest", () => {
    const three = addLevel(coinTwice());
    const back = removeLevel(three);
    expect(back).toEqual(coinTwice());
    const one = removeLevel(coinTwice());
    expect(levelCount(one.branches)).toBe(1);
    expect(one.branches.every((b) => b.children === undefined)).toBe(true);
    expect(removeLevel(one)).toEqual(one);
  });

  it("respects the limits", () => {
    let s = coinTwice();
    s = addLevel(addLevel(s));
    expect(levelCount(s.branches)).toBe(4);
    expect(canAddLevel(s)).toBe(false);
    expect(canAddBranch(s, [0, 0, 0, 0])).toBe(false);
    // 6 · 6 = 36 leaves: another full level would be 216.
    const six = { ...coinTwice(), branches: uniformBranches(Array.from({ length: 6 }, (_, i) => [String(i), "1/6"] as [string, string]), 2) };
    expect(canAddLevel(six)).toBe(false);
    expect(canAddBranch(six, [])).toBe(false);
    expect(canAddBranch(six, [0, 0])).toBe(true);
    expect(canAddBranch(coinTwice(), [])).toBe(true);
    // 64 leaves: a branch under an inner node would be a 65th.
    const full = { ...coinTwice(), branches: uniformBranches([["a", ""], ["b", ""], ["c", ""], ["d", ""]], 3) };
    expect(leafCount(full.branches)).toBe(64);
    expect(canAddBranch(full, [0])).toBe(false);
  });

  it("edits a field without touching the input", () => {
    const s = coinTwice();
    const next = setField(s, [1, 0], "prob", "0,3");
    expect(next.branches[1]!.children![0]!.prob).toBe("0,3");
    expect(s.branches[1]!.children![0]!.prob).toBe("0,5");
  });

  it("adds and removes branches; a node without branches is a leaf again", () => {
    let s = addBranch(coinTwice(), [0]);
    expect(s.branches[0]!.children).toHaveLength(3);
    s = addBranch(coinTwice(), []);
    expect(s.branches).toHaveLength(3);
    const leaf = addBranch(removeLevel(coinTwice()), [0]);
    expect(leaf.branches[0]!.children).toHaveLength(1);
    const back = removeNode(leaf, [0, 0]);
    expect(back.branches[0]!.children).toBeUndefined();
    expect(removeNode(coinTwice(), [1]).branches).toHaveLength(1);
  });

  it("explains refusals in Hungarian", () => {
    const err = (code: string) => ({ code: "diagram", reason: { code } });
    expect(describeProblem(err("invalid_count"), coinTwice()).message).toBe(hu.diagrams.problems.treeCount);
    expect(describeProblem(err("invalid_data"), coinTwice()).message).toBe(hu.diagrams.problems.treeData);
  });
});

describe("probability sums under a node", () => {
  it("reads decimals with a comma or point and fractions; letters are unknown", () => {
    expect(probValue("0,3")).toBeCloseTo(0.3);
    expect(probValue("0.25")).toBeCloseTo(0.25);
    expect(probValue("1/6")).toBeCloseTo(1 / 6);
    expect(probValue("p")).toBeNull();
    expect(probValue("1/0")).toBeNull();
    expect(probValue("")).toBeNull();
  });

  it("the presets are balanced", () => {
    expect(unbalanced(coinTwice())).toEqual([]);
    expect(unbalanced(ballsWithoutReplacement())).toEqual([]);
    expect(unbalanced(diceSixThrice())).toEqual([]);
  });

  it("names the node whose branches do not add up to 1 and skips groups with letters", () => {
    let s = setField(ballsWithoutReplacement(), [1, 0], "prob", "2/4");
    s = setField(s, [0], "prob", "p");
    const out = unbalanced(s);
    expect(out).toHaveLength(1);
    expect(out[0]!.path).toEqual([1]);
    expect(out[0]!.sum).toBeCloseTo(0.75);
  });
});

describe("a leaf's own result", () => {
  it("is stored when typed and dropped when cleared", () => {
    const s = setField(coinTwice(), [0, 0], "result", "1/4");
    expect(s.branches[0]!.children![0]!.result).toBe("1/4");
    const back = setField(s, [0, 0], "result", "  ");
    expect(back.branches[0]!.children![0]!).not.toHaveProperty("result");
    expect(back).toEqual(coinTwice());
  });

  it("is dropped when the leaf gets branches", () => {
    const s = setField(coinTwice(), [0, 0], "result", "1/4");
    expect(addBranch(s, [0, 0]).branches[0]!.children![0]!).not.toHaveProperty("result");
    expect(addLevel(s).branches[0]!.children![0]!).not.toHaveProperty("result");
  });
});
