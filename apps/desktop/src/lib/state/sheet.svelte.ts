/**
 * Active worksheet store (owner: editor workstream). The Feladatbank calls ONLY `addFromBank` / `addManyFromBank`
 * (Total Commander copy: a snapshot of the bank problem becomes a sheet item, ADR-005 §6).
 *
 * CONTRACT SKELETON — the editor workstream implements the full store (numbering, points, autosave, A/B groups,
 * B Csoport + Modellmegoldás actions) behind this same export.
 */
import type { Problem } from "../bindings/Problem";

class SheetState {
  /** Number of tasks on the active (A) sheet — the bank uses it for the "már a lapon" hint. */
  itemCount = $state(0);
  /** Bank problem ids already copied to group A. */
  originIds: Set<number> = $state(new Set());

  addFromBank(problem: Problem): void {
    this.addManyFromBank([problem]);
  }

  addManyFromBank(problems: Problem[]): void {
    for (const p of problems) this.originIds.add(p.id);
    this.itemCount += problems.length;
  }
}

export const sheet = new SheetState();
