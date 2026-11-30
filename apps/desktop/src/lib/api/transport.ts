/**
 * IPC transport (ADR-015). One dispatcher, three back-ends:
 *  1. inside Tauri: `invoke("call", { cmd, args })` → `hm_app::AppService::call`;
 *  2. plain browser with the dev bridge running (`hahn-matek-cli dev-server`, proxied by Vite at `/__hm`):
 *     the very same Rust dispatcher over loopback HTTP — used for Playwright screenshots / UI work;
 *  3. plain browser without the bridge: the in-memory mock (`mock.ts`) so `pnpm dev` alone still shows a live UI.
 * Errors always reject with a `CommandError` (`{ code: ... }`); Hungarian copy is chosen in `errors.ts`.
 */
import { invoke, isTauri } from "@tauri-apps/api/core";

import type { CommandError } from "../bindings/CommandError";

export type Args = Record<string, unknown>;
type Backend = (cmd: string, args: Args) => Promise<unknown>;

export type TransportKind = "tauri" | "bridge" | "mock";

let backend: Backend | null = null;
let kind: TransportKind = "mock";

const tauriBackend: Backend = (cmd, args) => invoke("call", { cmd, args });

const bridgeBackend: Backend = async (cmd, args) => {
  const res = await fetch("/__hm/call", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ cmd, args }),
  });
  const body: unknown = await res.json();
  if (!res.ok) throw body as CommandError;
  return body;
};

async function bridgeAvailable(): Promise<boolean> {
  try {
    const res = await fetch("/__hm/call", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ cmd: "app_status", args: {} }),
    });
    return res.ok;
  } catch {
    return false;
  }
}

/** Picks the back-end once (call at startup; `call` also triggers it lazily). */
export async function initTransport(): Promise<TransportKind> {
  if (backend) return kind;
  if (isTauri()) {
    backend = tauriBackend;
    kind = "tauri";
  } else if (await bridgeAvailable()) {
    backend = bridgeBackend;
    kind = "bridge";
  } else {
    const { mockBackend } = await import("./mock");
    backend = mockBackend;
    kind = "mock";
  }
  return kind;
}

export function transportKind(): TransportKind {
  return kind;
}

/** Test hook: install a fake back-end. */
export function setBackendForTests(fake: Backend | null, as: TransportKind = "mock"): void {
  backend = fake;
  kind = as;
}

export async function call<T>(cmd: string, args: Args = {}): Promise<T> {
  if (!backend) await initTransport();
  try {
    return (await backend!(cmd, args)) as T;
  } catch (err) {
    throw toCommandError(err);
  }
}

function toCommandError(err: unknown): CommandError {
  if (err && typeof err === "object" && "code" in err) return err as CommandError;
  if (typeof err === "string") {
    try {
      const parsed: unknown = JSON.parse(err);
      if (parsed && typeof parsed === "object" && "code" in parsed) return parsed as CommandError;
    } catch {
      /* not JSON */
    }
  }
  return { code: "storage" };
}

const mockListeners = new Map<string, Set<(payload: unknown) => void>>();

/** Mock back-end → UI events (the in-memory back-end has no Tauri event channel). */
export function emitMockEvent(name: string, payload: unknown = null): void {
  for (const cb of mockListeners.get(name) ?? []) cb(payload);
}

/** Backend events (Tauri `listen`; the mock back-end emits through `emitMockEvent`). Returns an unsubscribe function. */
export async function onEvent<T>(name: string, cb: (payload: T) => void): Promise<() => void> {
  if (!backend) await initTransport();
  if (kind === "tauri") {
    const { listen } = await import("@tauri-apps/api/event");
    return listen<T>(name, (e) => cb(e.payload));
  }
  if (kind !== "mock") return () => {};
  const handler = (payload: unknown) => cb(payload as T);
  const set = mockListeners.get(name) ?? new Set();
  set.add(handler);
  mockListeners.set(name, set);
  return () => set.delete(handler);
}
