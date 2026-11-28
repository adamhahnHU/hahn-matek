import { invoke, isTauri } from "@tauri-apps/api/core";

/** Mirrors `hm_store::model::Counts` (generated bindings replace this in Phase 1, ADR-001). */
export interface Counts {
  problems: number;
  sources: number;
  inbox_pending: number;
}

export interface AppStatus {
  version: string;
  schema_version: number;
  counts: Counts;
}

/** Returns `null` when running in a plain browser (UI development / screenshots without the backend). */
export async function getAppStatus(): Promise<AppStatus | null> {
  if (!isTauri()) return null;
  return invoke<AppStatus>("app_status");
}
