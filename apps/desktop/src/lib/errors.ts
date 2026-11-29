import type { CommandError } from "./bindings/CommandError";
import { hu } from "./i18n/hu";

/** Hungarian sentence for an IPC error (never shows codes or technical details). */
export function errorText(err: unknown): string {
  const code = (err && typeof err === "object" && "code" in err ? (err as CommandError).code : "storage") as string;
  return (hu.errors as Record<string, string>)[code] ?? hu.errors.storage;
}
