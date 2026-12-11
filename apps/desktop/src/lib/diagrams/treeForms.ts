/**
 * Pure spec transformations behind the probability-tree form (kept out of the component so they can be tested and
 * so a re-skinned UI reuses them unchanged). Limits mirror `hm_diagrams` (`tree.rs`).
 */
import type { TreeNode } from "../bindings/TreeNode";
import type { SpecOf } from "./model";
import { parseHu } from "./num";

export type TreeSpecT = SpecOf<"tree">;

export const MAX_LEVELS = 4;
export const MAX_BRANCHES = 6;
export const MAX_LEAVES = 64;
export const MAX_LABEL = 40;
export const MAX_PROB = 16;

/** Child indices from the start: `[0, 1]` is the second branch of the first branch. */
export type TreePath = number[];

const node = (label: string, prob: string, children: TreeNode[] = []): TreeNode => ({
  label,
  prob,
  ...(children.length ? { children } : {}),
});

/** The same `[label, prob]` branches under every node, `levels` deep. */
export function uniformBranches(
  branches: [string, string][],
  levels: number,
): TreeNode[] {
  return branches.map(([label, prob]) =>
    node(label, prob, levels > 1 ? uniformBranches(branches, levels - 1) : []),
  );
}

const base = (branches: TreeNode[], product = true): TreeSpecT => ({
  kind: "tree",
  root: "",
  branches,
  orientation: "left_to_right",
  show_outcomes: false,
  show_product: product,
});

/** Mirrors `hm_diagrams::default_spec("tree")`. */
export function coinTwice(): TreeSpecT {
  return base(uniformBranches([["F", "0,5"], ["I", "0,5"]], 2));
}

/** Two balls drawn without replacement from 3 red (P) and 2 blue (K) ones. */
export function ballsWithoutReplacement(): TreeSpecT {
  return base([
    node("P", "3/5", [node("P", "2/4"), node("K", "2/4")]),
    node("K", "2/5", [node("P", "3/4"), node("K", "1/4")]),
  ]);
}

/** A die thrown three times: six (H) or not six (N). */
export function diceSixThrice(): TreeSpecT {
  return base(uniformBranches([["H", "1/6"], ["N", "5/6"]], 3));
}

// ---------------------------------------------------------------- reading

export interface TreeRow {
  path: TreePath;
  /** 1 for the first level. */
  depth: number;
  node: TreeNode;
}

/** Every node in drawing order (depth first), without the start. */
export function rows(spec: TreeSpecT): TreeRow[] {
  const out: TreeRow[] = [];
  const walk = (list: TreeNode[], prefix: TreePath) =>
    list.forEach((n, i) => {
      const path = [...prefix, i];
      out.push({ path, depth: path.length, node: n });
      walk(n.children ?? [], path);
    });
  walk(spec.branches, []);
  return out;
}

export function leafCount(list: TreeNode[]): number {
  return list.reduce(
    (sum, n) => sum + (n.children?.length ? leafCount(n.children) : 1),
    0,
  );
}

export function levelCount(list: TreeNode[]): number {
  return list.length
    ? 1 + Math.max(...list.map((n) => levelCount(n.children ?? [])))
    : 0;
}

/** `1.`, `1.2.` … — how the form numbers a row. */
export const pathName = (path: TreePath): string =>
  `${path.map((i) => i + 1).join(".")}.`;

function listAt(spec: TreeSpecT, path: TreePath): TreeNode[] | null {
  let list = spec.branches;
  for (const i of path) {
    const n = list[i];
    if (!n) return null;
    n.children ??= [];
    list = n.children;
  }
  return list;
}

/**
 * Read-only lookup of the branch list under `path` (`[]` is the start). Unlike `listAt` it never writes, so it is
 * safe on the component's reactive `$state` proxy (the limit checks run from the template).
 */
function peekAt(spec: TreeSpecT, path: TreePath): TreeNode[] | null {
  let list = spec.branches;
  for (const i of path) {
    const n = list[i];
    if (!n) return null;
    list = n.children ?? [];
  }
  return list;
}

/**
 * A plain deep copy. The spec is JSON data by contract; `structuredClone` would throw on a Svelte 5 `$state` proxy
 * ("could not be cloned"), which crashed the tree editor on open (UX audit §10).
 */
const clone = (spec: TreeSpecT): TreeSpecT => JSON.parse(JSON.stringify(spec)) as TreeSpecT;

// ---------------------------------------------------------------- sums

/** The value of a probability as typed (`0,3`, `0.3`, `1/6`), or `null` for letters (`p`, `1−p`) or junk. */
export function probValue(text: string): number | null {
  const parts = text.split("/");
  if (parts.length > 2) return null;
  const num = parseHu(parts[0] ?? "");
  if (num === null) return null;
  if (parts.length === 1) return num;
  const den = parseHu(parts[1]!);
  return den ? num / den : null;
}

export interface UnbalancedBranches {
  /** The node the branches start from (`[]` is the start). */
  path: TreePath;
  sum: number;
}

/**
 * Branch groups whose probabilities are all numbers but do not add up to 1. Groups with a letter or an empty field
 * are skipped (the sum cannot be checked). Advisory only: the form still accepts the tree.
 */
export function unbalanced(spec: TreeSpecT): UnbalancedBranches[] {
  const out: UnbalancedBranches[] = [];
  const walk = (list: TreeNode[], path: TreePath) => {
    if (list.length > 0) {
      const values = list.map((n) => probValue(n.prob));
      if (values.every((v): v is number => v !== null)) {
        const sum = values.reduce((a, b) => a + b, 0);
        if (Math.abs(sum - 1) > 1e-9) out.push({ path, sum });
      }
    }
    list.forEach((n, i) => walk(n.children ?? [], [...path, i]));
  };
  walk(spec.branches, []);
  return out;
}

// ---------------------------------------------------------------- limits

/** A branch can be added under the node at `path` (`[]` is the start). */
export function canAddBranch(spec: TreeSpecT, path: TreePath): boolean {
  const list = peekAt(spec, path);
  if (!list) return false;
  if (list.length >= MAX_BRANCHES || path.length >= MAX_LEVELS) return false;
  // A leaf that gains its first branch stays one leaf; any further branch adds one.
  const parent = path.length ? peekAt(spec, path.slice(0, -1)) : null;
  const isLeaf = path.length > 0 && !(parent?.[path[path.length - 1]!]?.children?.length);
  return leafCount(spec.branches) + (isLeaf ? 0 : 1) <= MAX_LEAVES;
}

/** One more level (a copy of the first level under every leaf) fits the limits. */
export function canAddLevel(spec: TreeSpecT): boolean {
  const levels = levelCount(spec.branches);
  const leaves = leafCount(spec.branches);
  return (
    spec.branches.length > 0 &&
    levels < MAX_LEVELS &&
    leaves * spec.branches.length <= MAX_LEAVES
  );
}

// ---------------------------------------------------------------- editing

export function setField(
  spec: TreeSpecT,
  path: TreePath,
  field: "label" | "prob" | "result",
  value: string,
): TreeSpecT {
  const next = clone(spec);
  const list = listAt(next, path.slice(0, -1));
  const n = list?.[path[path.length - 1]!];
  // An empty leaf result means "use the computed product": drop it rather than store "".
  if (n && field === "result" && value.trim() === "") delete n.result;
  else if (n) n[field] = value;
  return next;
}

/** Adds an empty branch under the node at `path` (`[]` is the start). */
export function addBranch(spec: TreeSpecT, path: TreePath): TreeSpecT {
  const next = clone(spec);
  const list = listAt(next, path);
  if (list) list.push({ label: "", prob: "" });
  if (path.length) {
    const owner = listAt(next, path.slice(0, -1))?.[path[path.length - 1]!];
    if (owner) delete owner.result;
  }
  return next;
}

export function removeNode(spec: TreeSpecT, path: TreePath): TreeSpecT {
  const next = clone(spec);
  const list = listAt(next, path.slice(0, -1));
  list?.splice(path[path.length - 1]!, 1);
  // A node left without branches is a leaf again: drop the empty list.
  const parent = path.length > 1 ? listAt(next, path.slice(0, -2)) : null;
  const owner = parent?.[path[path.length - 2]!];
  if (owner && !owner.children?.length) delete owner.children;
  return next;
}

/**
 * New level: every leaf gets the branches of the first level (labels and probabilities), which is exactly what a
 * repeated experiment looks like. Probabilities can be changed per node afterwards.
 */
export function addLevel(spec: TreeSpecT): TreeSpecT {
  const next = clone(spec);
  const template = spec.branches.map(
    (b): TreeNode => ({ label: b.label, prob: b.prob }),
  );
  const grow = (list: TreeNode[]) =>
    list.forEach((n) => {
      if (n.children?.length) grow(n.children);
      else {
        // A leaf that gets branches is no longer an end: its own result would be stale.
        delete n.result;
        n.children = template.map((t) => ({ ...t }));
      }
    });
  grow(next.branches);
  return next;
}

/** Removes the last level: the deepest nodes disappear. */
export function removeLevel(spec: TreeSpecT): TreeSpecT {
  const next = clone(spec);
  const depth = levelCount(next.branches);
  const cut = (list: TreeNode[], level: number) =>
    list.forEach((n) => {
      if (level === depth - 1) delete n.children;
      else if (n.children?.length) cut(n.children, level + 1);
    });
  if (depth > 1) cut(next.branches, 1);
  return next;
}
