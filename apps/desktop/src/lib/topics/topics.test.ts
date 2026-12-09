import { describe, expect, it } from "vitest";

import type { TopicKind } from "../bindings/TopicKind";
import type { TopicNode } from "../bindings/TopicNode";
import { dropPlacement, moveBlocked, nodeActions, topicErrorText, zoneAt } from "./edit-logic";
import { buildTree, countEmpty, flattenRows, pathLabel, pathOf, subtreeIds, treeKey, visibleTree } from "./tree";

function n(id: number, parent: number | null, name: string, kind: TopicKind, total: number, sort = 0, fo: TopicNode["temakor_fo"] = "gondolkodasi_modszerek"): TopicNode {
  return { id, parent_id: parent, name, temakor_fo: fo, grade_hint: null, sort, kind, direct_count: total, total_count: total };
}

// Gondolkodási módszerek
//  ├ Részhalmazok (anchor, 3)
//  │   └ Intervallumok (custom, 0)
//  ├ Venn-ábrák (anchor, 2)
//  │   └ Logikai szita (custom, 2)
//  └ Permutáció (anchor, 0)
// Geometria (other branch)
const NODES: TopicNode[] = [
  n(1, null, "Gondolkodási módszerek", "root", 5),
  n(2, 1, "Részhalmazok", "anchor", 3, 0),
  n(3, 2, "Intervallumok", "custom", 0, 0),
  n(4, 1, "Venn-ábrák", "anchor", 2, 1),
  n(5, 4, "Logikai szita", "custom", 2, 0),
  n(6, 1, "Permutáció", "anchor", 0, 2),
  n(10, null, "Geometria", "root", 0, 1, "geometria"),
  n(11, 10, "Vektorok", "anchor", 0, 0, "geometria"),
];

describe("tree building", () => {
  it("nests by parent and orders by sort", () => {
    const shuffled = [...NODES].reverse();
    const tree = buildTree(shuffled);
    expect(tree.map((t) => t.node.name)).toEqual(["Gondolkodási módszerek", "Geometria"]);
    expect(tree[0]!.children.map((c) => c.node.name)).toEqual(["Részhalmazok", "Venn-ábrák", "Permutáció"]);
    expect(tree[0]!.children[1]!.children[0]!.depth).toBe(3);
  });

  it("builds paths and labels", () => {
    expect(pathOf(NODES, 5)).toEqual(["Gondolkodási módszerek", "Venn-ábrák", "Logikai szita"]);
    expect(pathLabel(pathOf(NODES, 5))).toBe("Venn-ábrák › Logikai szita");
    expect(pathLabel(pathOf(NODES, 5), true)).toBe("Gondolkodási módszerek › Venn-ábrák › Logikai szita");
    expect(pathLabel(["Geometria"])).toBe("Geometria");
  });

  it("collects subtrees", () => {
    expect([...subtreeIds(NODES, 4)].sort()).toEqual([4, 5]);
  });
});

describe("empty topics", () => {
  const tree = buildTree(NODES);
  const names = (items: ReturnType<typeof buildTree>): string[] => items.flatMap((i) => [i.node.name, ...names(i.children)]);

  it("hides zero-count nodes by default", () => {
    const v = visibleTree(tree, { showEmpty: false, selectedId: null });
    expect(names(v)).toEqual(["Gondolkodási módszerek", "Részhalmazok", "Venn-ábrák", "Logikai szita"]);
  });

  it("shows everything on request", () => {
    expect(names(visibleTree(tree, { showEmpty: true, selectedId: null }))).toHaveLength(NODES.length);
  });

  it("keeps the selected node and the way to it", () => {
    const v = visibleTree(tree, { showEmpty: false, selectedId: 3 });
    expect(names(v)).toContain("Intervallumok");
    const g = visibleTree(tree, { showEmpty: false, selectedId: 11 });
    expect(names(g)).toEqual(expect.arrayContaining(["Geometria", "Vektorok"]));
  });

  it("counts empty nodes", () => {
    expect(countEmpty(NODES)).toBe(4);
  });
});

describe("keyboard navigation", () => {
  const tree = buildTree(NODES);
  const open = new Set([1]);
  const rows = flattenRows(tree, open);

  it("flattens only expanded nodes", () => {
    expect(rows.map((r) => r.item.node.id)).toEqual([1, 2, 4, 6, 10]);
    expect(rows[1]!.pos).toBe(1);
    expect(rows[1]!.size).toBe(3);
  });

  it("moves with arrows", () => {
    expect(treeKey(rows, open, 1, "ArrowDown")).toEqual({ kind: "focus", id: 2 });
    expect(treeKey(rows, open, 2, "ArrowUp")).toEqual({ kind: "focus", id: 1 });
    expect(treeKey(rows, open, 10, "ArrowDown")).toBeNull();
    expect(treeKey(rows, open, 4, "End")).toEqual({ kind: "focus", id: 10 });
  });

  it("expands, descends, collapses and goes to the parent", () => {
    expect(treeKey(rows, open, 2, "ArrowRight")).toEqual({ kind: "expand", id: 2 });
    expect(treeKey(rows, open, 1, "ArrowRight")).toEqual({ kind: "focus", id: 2 });
    expect(treeKey(rows, open, 1, "ArrowLeft")).toEqual({ kind: "collapse", id: 1 });
    expect(treeKey(rows, open, 6, "ArrowLeft")).toEqual({ kind: "focus", id: 1 });
    expect(treeKey(rows, open, 6, "ArrowRight")).toBeNull();
  });

  it("selects with Enter and Space", () => {
    expect(treeKey(rows, open, 4, "Enter")).toEqual({ kind: "activate", id: 4 });
    expect(treeKey(rows, open, 4, " ")).toEqual({ kind: "activate", id: 4 });
    expect(treeKey(rows, open, 4, "x")).toBeNull();
  });
});

describe("what a node allows", () => {
  const by = (id: number) => NODES.find((x) => x.id === id)!;

  it("roots cannot be renamed, moved, merged or deleted", () => {
    const a = nodeActions(NODES, by(1));
    expect(a.rename.ok).toBe(false);
    expect(a.move.ok).toBe(false);
    expect(a.merge.ok).toBe(false);
    expect(a.delete.ok).toBe(false);
    expect(a.addChild.ok).toBe(true);
    if (!a.delete.ok) expect(a.delete.reason).toContain("nem törölhetők");
  });

  it("anchors can be renamed and moved but not merged away or deleted", () => {
    const a = nodeActions(NODES, by(4));
    expect([a.rename.ok, a.addChild.ok, a.move.ok, a.merge.ok, a.delete.ok]).toEqual([true, true, true, false, false]);
  });

  it("custom nodes can do everything", () => {
    const a = nodeActions(NODES, by(5));
    expect([a.rename.ok, a.move.ok, a.merge.ok, a.delete.ok]).toEqual([true, true, true, true]);
  });

  it("refuses new children at the depth limit", () => {
    const deep = [
      ...NODES,
      n(20, 5, "Szint 4", "custom", 0),
      n(21, 20, "Szint 5", "custom", 0),
    ];
    expect(nodeActions(deep, deep.find((x) => x.id === 21)!).addChild.ok).toBe(false);
    expect(nodeActions(deep, deep.find((x) => x.id === 20)!).addChild.ok).toBe(true);
  });

  it("blocks invalid move targets", () => {
    const blocked = moveBlocked(NODES, by(4));
    expect(blocked.has(4)).toBe(true); // itself
    expect(blocked.has(5)).toBe(true); // own subtree
    expect(blocked.has(1)).toBe(true); // already its parent
    expect(blocked.has(2)).toBe(false);
    expect(blocked.has(10)).toBe(false); // other branches are never listed by the picker; not part of this set
  });
});

describe("drag and drop placement", () => {
  it("reorders within a parent", () => {
    // Permutáció (last) before Részhalmazok (first)
    expect(dropPlacement(NODES, 6, 2, "before")).toEqual({ parentId: 1, index: 0 });
    // Részhalmazok after Venn-ábrák: siblings without it = [Venn, Perm] → index 1
    expect(dropPlacement(NODES, 2, 4, "after")).toEqual({ parentId: 1, index: 1 });
  });

  it("ignores a drop that would not change anything", () => {
    expect(dropPlacement(NODES, 4, 2, "after")).toBeNull();
    expect(dropPlacement(NODES, 2, 4, "before")).toBeNull();
  });

  it("moves under another node", () => {
    expect(dropPlacement(NODES, 6, 4, "inside")).toEqual({ parentId: 4 });
    expect(dropPlacement(NODES, 3, 4, "after")).toEqual({ parentId: 1, index: 2 });
  });

  it("refuses other branches, roots and own subtree", () => {
    expect(dropPlacement(NODES, 6, 11, "inside")).toBeNull();
    expect(dropPlacement(NODES, 1, 2, "inside")).toBeNull();
    expect(dropPlacement(NODES, 4, 5, "inside")).toBeNull();
    expect(dropPlacement(NODES, 4, 1, "before")).toBeNull(); // beside a root
  });

  it("refuses a name clash under the new parent", () => {
    const clash = [...NODES, n(7, 4, "Permutáció", "custom", 0)];
    expect(dropPlacement(clash, 6, 4, "inside")).toBeNull();
  });

  it("refuses to go deeper than five levels", () => {
    const deep = [...NODES, n(20, 5, "Szint 4", "custom", 0), n(21, 20, "Szint 5", "custom", 0)];
    expect(dropPlacement(deep, 6, 21, "inside")).toBeNull();
  });

  it("maps the pointer position to a zone", () => {
    expect(zoneAt(2, 32)).toBe("before");
    expect(zoneAt(16, 32)).toBe("inside");
    expect(zoneAt(30, 32)).toBe("after");
  });
});

describe("error copy", () => {
  const fb = () => "másik";
  it("words invalid_input fields in Hungarian", () => {
    expect(topicErrorText({ code: "invalid_input", field: "name" }, fb)).toMatch(/Ilyen nevű/);
    expect(topicErrorText({ code: "invalid_input", field: "parent_id" }, fb)).toMatch(/nem lehet áthelyezni/);
    expect(topicErrorText({ code: "invalid_input", field: "move_problems_to" }, fb)).toMatch(/hová kerüljenek/);
  });
  it("defers other errors", () => {
    expect(topicErrorText({ code: "storage" }, fb)).toBe("másik");
  });
});
