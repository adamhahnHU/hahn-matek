/** Drag-and-drop contract between the Feladatbank (source) and the sheet (target). */
export const PROBLEM_DRAG_TYPE = "application/x-hahn-matek-problem";

/** Payload: the dragged problem ids (multi-select drags several). */
export interface ProblemDragPayload {
  ids: number[];
}
