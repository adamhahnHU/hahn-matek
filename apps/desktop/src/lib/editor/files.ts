/**
 * Saving exported files. Inside the desktop app: the native "Mentés másként" dialog (`@tauri-apps/plugin-dialog`,
 * loaded on demand) picks a path, and the backend writes the file itself (`save_path`). In a plain browser
 * (dev / Bemutató mód) the returned bytes are downloaded.
 */
import { isTauri } from "@tauri-apps/api/core";

import { hu } from "../i18n/hu";

export type FileKind = "pdf" | "docx";

const MIME: Record<FileKind, string> = {
  pdf: "application/pdf",
  docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
};

export function inDesktopApp(): boolean {
  try {
    return isTauri();
  } catch {
    return false;
  }
}

/** Native save dialog; `null` when the teacher cancelled. Only call inside the desktop app. */
export async function pickSavePath(fileName: string, kind: FileKind): Promise<string | null> {
  const { save } = await import("@tauri-apps/plugin-dialog");
  const path = await save({
    defaultPath: fileName,
    filters: [{ name: kind === "pdf" ? hu.editor.export.pdfFilter : hu.editor.export.docxFilter, extensions: [kind] }],
  });
  return path ?? null;
}

export function base64ToBytes(b64: string): Uint8Array<ArrayBuffer> {
  const bin = atob(b64);
  const out = new Uint8Array(new ArrayBuffer(bin.length));
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

export function blobFromBase64(b64: string, kind: FileKind): Blob {
  return new Blob([base64ToBytes(b64)], { type: MIME[kind] });
}

/** Browser download of base64 content. */
export function downloadBase64(b64: string, fileName: string, kind: FileKind): void {
  const url = URL.createObjectURL(blobFromBase64(b64, kind));
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

/** File name only (the teacher never sees full paths). */
export function baseName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
