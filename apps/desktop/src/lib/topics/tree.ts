/** Topic tree logic shared by the bank filter, the Témakörök settings page and the problem picker (pure, unit-tested). */
import type { TopicNode } from "../bindings/TopicNode";

/** Deepest allowed level; a branch root is level 1 (mirrors `hm_store::topics::MAX_DEPTH`). */
export const MAX_DEPTH = 5;

export interface TreeItem {
  node: TopicNode;
  children: TreeItem[];
  /** 1 for a branch root. */
  depth: number;
}

export interface TreeRow {
  item: TreeItem;
  parentId: number | null;
  /** 1-based position among its visible siblings and their number (for the accessibility tree). */
  pos: number;
  size: number;
}

const bySort = (a: TopicNode, b: TopicNode) => a.sort - b.sort || a.id - b.id;

/** Nested tree from the flat list; siblings ordered by `sort`. Orphans (unknown parent) are ignored. */
export function buildTree(nodes: TopicNode[]): TreeItem[] {
  const kids = new Map<number | null, TopicNode[]>();
  for (const n of nodes) {
    const list = kids.get(n.parent_id);
    if (list) list.push(n);
    else kids.set(n.parent_id, [n]);
  }
  const make = (n: TopicNode, depth: number): TreeItem => ({
    node: n,
    depth,
    children: (kids.get(n.id) ?? []).sort(bySort).map((c) => make(c, depth + 1)),
  });
  return (kids.get(null) ?? []).sort(bySort).map((r) => make(r, 1));
}

export function byId(nodes: TopicNode[]): Map<number, TopicNode> {
  return new Map(nodes.map((n) => [n.id, n]));
}

/** Names from the branch root down to the node ("Halmazok › Intervallumok"-style parts). */
export function pathOf(nodes: TopicNode[], id: number): string[] {
  const map = byId(nodes);
  const out: string[] = [];
  let cur = map.get(id);
  let guard = 0;
  while (cur && guard++ < 16) {
    out.unshift(cur.name);
    cur = cur.parent_id == null ? undefined : map.get(cur.parent_id);
  }
  return out;
}

/** Display form of a path, branch root left out when it has further elements ("Venn-ábrák › Logikai szita"). */
export function pathLabel(path: string[], withRoot = false): string {
  const parts = withRoot || path.length <= 1 ? path : path.slice(1);
  return parts.join(" › ");
}

/** Ids of every ancestor of `id`, nearest first. */
export function ancestorIds(nodes: TopicNode[], id: number): number[] {
  const map = byId(nodes);
  const out: number[] = [];
  let cur = map.get(id);
  while (cur && cur.parent_id != null && out.length < 16) {
    out.push(cur.parent_id);
    cur = map.get(cur.parent_id);
  }
  return out;
}

/** The node and all its descendants. */
export function subtreeIds(nodes: TopicNode[], id: number): Set<number> {
  const kids = new Map<number, number[]>();
  for (const n of nodes) if (n.parent_id != null) kids.set(n.parent_id, [...(kids.get(n.parent_id) ?? []), n.id]);
  const out = new Set<number>([id]);
  const stack = [id];
  while (stack.length) {
    for (const c of kids.get(stack.pop()!) ?? []) {
      if (out.has(c)) continue;
      out.add(c);
      stack.push(c);
    }
  }
  return out;
}

/** Longest chain below the node, in levels (a leaf has height 1). */
export function heightOf(nodes: TopicNode[], id: number): number {
  const tree = buildTree(nodes);
  const find = (items: TreeItem[]): TreeItem | undefined => {
    for (const it of items) {
      if (it.node.id === id) return it;
      const hit = find(it.children);
      if (hit) return hit;
    }
    return undefined;
  };
  const h = (it: TreeItem): number => 1 + Math.max(0, ...it.children.map(h));
  const item = find(tree);
  return item ? h(item) : 1;
}

export function depthOf(nodes: TopicNode[], id: number): number {
  return ancestorIds(nodes, id).length + 1;
}

/**
 * Drops the nodes the bank filter should not show: with `showEmpty` off, subtrees without any problem go away —
 * except the selected node (and the way to it), which always stays visible.
 */
export function visibleTree(items: TreeItem[], opts: { showEmpty: boolean; selectedId: number | null }): TreeItem[] {
  if (opts.showEmpty) return items;
  const keep = (it: TreeItem): TreeItem | null => {
    const children = it.children.map(keep).filter((c): c is TreeItem => c !== null);
    const selfOrChild = it.node.total_count > 0 || it.node.id === opts.selectedId || children.length > 0;
    return selfOrChild ? { ...it, children } : null;
  };
  return items.map(keep).filter((i): i is TreeItem => i !== null);
}

/** How many nodes are hidden by the empty-topic rule (for the toggle's hint). */
export function countEmpty(nodes: TopicNode[]): number {
  return nodes.filter((n) => n.total_count === 0).length;
}

/** Rows in display order, descending only into expanded nodes. */
export function flattenRows(items: TreeItem[], expanded: ReadonlySet<number>, parentId: number | null = null): TreeRow[] {
  const out: TreeRow[] = [];
  items.forEach((item, i) => {
    out.push({ item, parentId, pos: i + 1, size: items.length });
    if (expanded.has(item.node.id)) out.push(...flattenRows(item.children, expanded, item.node.id));
  });
  return out;
}

/** Ids to expand so that `id` is visible. */
export function expandPathTo(nodes: TopicNode[], id: number): number[] {
  return ancestorIds(nodes, id);
}

/** Default expansion: every branch root open. */
export function defaultExpanded(nodes: TopicNode[]): number[] {
  return nodes.filter((n) => n.parent_id == null).map((n) => n.id);
}

/** Roving keyboard focus: next row id for an arrow key, or the node to expand/collapse/select. */
export type TreeKeyResult =
  | { kind: "focus"; id: number }
  | { kind: "expand"; id: number }
  | { kind: "collapse"; id: number }
  | { kind: "activate"; id: number }
  | null;

export function treeKey(rows: TreeRow[], expanded: ReadonlySet<number>, currentId: number, key: string): TreeKeyResult {
  const i = rows.findIndex((r) => r.item.node.id === currentId);
  if (i < 0) return null;
  const row = rows[i]!;
  const hasKids = row.item.children.length > 0;
  switch (key) {
    case "ArrowDown":
      return i + 1 < rows.length ? { kind: "focus", id: rows[i + 1]!.item.node.id } : null;
    case "ArrowUp":
      return i > 0 ? { kind: "focus", id: rows[i - 1]!.item.node.id } : null;
    case "Home":
      return { kind: "focus", id: rows[0]!.item.node.id };
    case "End":
      return { kind: "focus", id: rows[rows.length - 1]!.item.node.id };
    case "ArrowRight":
      if (!hasKids) return null;
      return expanded.has(row.item.node.id) ? { kind: "focus", id: row.item.children[0]!.node.id } : { kind: "expand", id: row.item.node.id };
    case "ArrowLeft":
      if (hasKids && expanded.has(row.item.node.id)) return { kind: "collapse", id: row.item.node.id };
      return row.parentId != null ? { kind: "focus", id: row.parentId } : null;
    case "Enter":
    case " ":
      return { kind: "activate", id: row.item.node.id };
    default:
      return null;
  }
}
