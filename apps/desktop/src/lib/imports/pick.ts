/**
 * File picking for the importers. Inside the desktop app the native "Megnyitás" dialog (`@tauri-apps/plugin-dialog`,
 * loaded on demand) yields a path that the backend reads itself. In a plain browser an `<input type=file>` yields
 * the bytes (base64), which go through the `*_bytes` commands.
 */
import { transportKind } from "../api/transport";
import { inDesktopApp } from "../editor/files";
import { fileToBase64 } from "../capture/inbox-logic";

export type Picked = { kind: "path"; path: string; name: string } | { kind: "bytes"; name: string; base64: string };

export type ImportKind = "pack" | "word";

const EXTENSIONS: Record<ImportKind, string[]> = { pack: ["zip"], word: ["docx", "doc"] };

export const acceptAttr = (kind: ImportKind): string => (kind === "pack" ? ".zip" : ".docx,.doc");

const baseName = (p: string): string => p.split(/[\\/]/).pop() ?? p;

/** Native dialog when running in the desktop app; `undefined` means "use the browser input instead". */
export async function pickNative(kind: ImportKind, filterName: string): Promise<Picked | null | undefined> {
  if (!inDesktopApp()) return undefined;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ multiple: false, directory: false, filters: [{ name: filterName, extensions: EXTENSIONS[kind] }] });
  return typeof path === "string" ? { kind: "path", path, name: baseName(path) } : null;
}

/**
 * A browser-chosen file. In the in-memory demo back-end the *file name* stands in for a path, so the complete flow
 * (including the package preview) can be shown without a real file system; with the real dev bridge the bytes are sent.
 */
export async function fromBrowserFile(file: File): Promise<Picked> {
  if (transportKind() === "mock") return { kind: "path", path: file.name, name: file.name };
  return { kind: "bytes", name: file.name, base64: await fileToBase64(file) };
}
