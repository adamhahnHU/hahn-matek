/**
 * Which editor a ribbon action applies to. Pure, so it can be tested without a browser: the ribbon never edits a
 * formula that belongs to an editor that is no longer the active one, nor one that has lost focus.
 */
export type InsertTarget = "math" | "text" | "none";

export interface TargetInput {
  /** The one live text editor (null when nothing is being edited). */
  editor: object | null;
  /** The formula view with an open field, if any. */
  math: { owner: object | null; connected: boolean } | null;
  /** True while the open formula field has the keyboard focus. */
  mathFocused: boolean;
}

export function resolveTarget(i: TargetInput): InsertTarget {
  if (!i.editor) return "none";
  const m = i.math;
  if (m && m.connected && m.owner === i.editor && i.mathFocused) return "math";
  return "text";
}
