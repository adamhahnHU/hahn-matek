/** Rules of the Témakörök settings page (what each node allows, valid targets, drag-and-drop placement). Pure. */
import type { CommandError } from "../bindings/CommandError";
import type { TopicNode } from "../bindings/TopicNode";
import { hu } from "../i18n/hu";
import { depthOf, heightOf, MAX_DEPTH, subtreeIds } from "./tree";

export type Gate = { ok: true } | { ok: false; reason: string };
export interface NodeActions {
  rename: Gate;
  addChild: Gate;
  move: Gate;
  merge: Gate;
  delete: Gate;
}

const OK: Gate = { ok: true };
const no = (reason: string): Gate => ({ ok: false, reason });

/** Which actions the settings page offers for a node, with the Hungarian reason when one is unavailable. */
export function nodeActions(nodes: TopicNode[], node: TopicNode): NodeActions {
  const d = hu.topics.settings.disabled;
  const addChild = depthOf(nodes, node.id) >= MAX_DEPTH ? no(d.tooDeep) : OK;
  if (node.kind === "root") {
    return { rename: no(d.rootRename), addChild, move: no(d.rootMove), merge: no(d.rootMerge), delete: no(d.rootDelete) };
  }
  const tree = subtreeIds(nodes, node.id);
  const hasOfficial = nodes.some((n) => tree.has(n.id) && n.kind !== "custom");
  return {
    rename: OK,
    addChild,
    move: OK,
    merge: node.kind === "anchor" ? no(d.anchorMerge) : OK,
    delete: node.kind === "anchor" ? no(d.anchorDelete) : hasOfficial ? no(d.containsAnchor) : OK,
  };
}

export function sameName(a: string, b: string): boolean {
  const f = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
  return f(a) === f(b);
}

const sameBranch = (nodes: TopicNode[], node: TopicNode) => nodes.filter((n) => n.temakor_fo === node.temakor_fo);

/** Nodes of the same NAT branch `node` may not be moved under (itself, its subtree, too deep, same parent, name clash). */
export function moveBlocked(nodes: TopicNode[], node: TopicNode): Set<number> {
  const tree = subtreeIds(nodes, node.id);
  const h = heightOf(nodes, node.id);
  const blocked = new Set<number>();
  for (const n of sameBranch(nodes, node)) {
    const clash = n.id !== node.parent_id && nodes.some((s) => s.parent_id === n.id && s.id !== node.id && sameName(s.name, node.name));
    if (tree.has(n.id) || n.id === node.parent_id || depthOf(nodes, n.id) + h > MAX_DEPTH || clash) blocked.add(n.id);
  }
  return blocked;
}

/** Merging and deleting exclude only the node itself and its subtree. */
export function subtreeBlocked(nodes: TopicNode[], node: TopicNode): Set<number> {
  return subtreeIds(nodes, node.id);
}

export type DropZone = "before" | "after" | "inside";
export interface Placement {
  parentId: number;
  /** Position among the new siblings with the dragged node removed (`undefined` = last). */
  index?: number;
}

const order = (a: TopicNode, b: TopicNode) => a.sort - b.sort || a.id - b.id;

/** Where a drop lands, or `null` when it is not allowed (other NAT branch, onto own subtree, too deep, beside a root). */
export function dropPlacement(nodes: TopicNode[], dragId: number, targetId: number, zone: DropZone): Placement | null {
  const drag = nodes.find((n) => n.id === dragId);
  const target = nodes.find((n) => n.id === targetId);
  if (!drag || !target || drag.kind === "root" || drag.temakor_fo !== target.temakor_fo) return null;
  if (subtreeIds(nodes, dragId).has(targetId)) return null;
  const parentId = zone === "inside" ? target.id : target.parent_id;
  if (parentId == null) return null;
  if (depthOf(nodes, parentId) + heightOf(nodes, dragId) > MAX_DEPTH) return null;
  const siblings = nodes.filter((n) => n.parent_id === parentId && n.id !== dragId).sort(order);
  if (parentId !== drag.parent_id && siblings.some((s) => sameName(s.name, drag.name))) return null;
  if (zone === "inside") return parentId === drag.parent_id && siblings.length === 0 ? null : { parentId };
  const at = siblings.findIndex((s) => s.id === targetId);
  const index = zone === "before" ? at : at + 1;
  if (parentId === drag.parent_id) {
    const current = nodes.filter((n) => n.parent_id === parentId).sort(order).findIndex((n) => n.id === dragId);
    if (current === index) return null; // already there
  }
  return { parentId, index };
}

/** Which part of a row the pointer is over. */
export function zoneAt(offsetY: number, height: number): DropZone {
  const r = height > 0 ? offsetY / height : 0.5;
  return r < 0.28 ? "before" : r > 0.72 ? "after" : "inside";
}

/** Hungarian sentence for a topic-command error; `invalid_input { field }` gets a specific text, anything else `fallback`. */
export function topicErrorText(err: unknown, fallback: (e: unknown) => string): string {
  const e = err as CommandError | null;
  const t = hu.topics.settings.errors;
  if (e && typeof e === "object" && e.code === "invalid_input") {
    switch (e.field) {
      case "name":
        return t.name;
      case "parent_id":
        return t.parent;
      case "into":
      case "id":
        return t.target;
      case "move_problems_to":
        return t.moveProblems;
      default:
        return t.fallback;
    }
  }
  return fallback(err);
}
