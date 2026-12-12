/**
 * External image upload helper for the editor (desktop Tauri file dialog + persistent browser `<input type="file">`
 * fallback + paste/drop). Keeps the browser click path synchronous inside the user gesture so file pickers work
 * reliably across WebView2, Chromium, Firefox, and Safari, and never leaves buttons stuck spinning on cancel.
 */
import { api } from "../api/commands";
import type { Figure } from "../bindings/Figure";
import { fileToBase64 } from "../capture/inbox-logic";
import { hu } from "../i18n/hu";
import { inDesktopApp } from "./files";

const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg"];
const ACCEPT_IMAGES = "image/png,image/jpeg,image/webp,image/gif,image/bmp,image/svg+xml,.svg";

let sharedInput: HTMLInputElement | null = null;
let pendingFileHandler: ((file: File) => void) | null = null;

/** Ensures one persistent hidden `<input type="file">` exists in the document for browser-mode image uploads. */
function ensureBrowserImageInput(): HTMLInputElement {
  if (sharedInput && sharedInput.isConnected) return sharedInput;
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ACCEPT_IMAGES;
  input.className = "sr-only";
  input.tabIndex = -1;
  input.setAttribute("aria-hidden", "true");
  input.dataset["hmImageUpload"] = "";
  input.addEventListener("change", () => {
    const file = input.files?.[0];
    input.value = "";
    const handler = pendingFileHandler;
    pendingFileHandler = null;
    if (file && handler) handler(file);
  });
  document.body.appendChild(input);
  sharedInput = input;
  return input;
}

/** Uploads a browser `File` object and returns the stored `Figure::Asset`. */
export async function uploadImageFile(file: File): Promise<Figure> {
  const b64 = await fileToBase64(file);
  return api.uploadImageBytes(file.name, b64);
}

/**
 * Opens the image file picker (desktop dialog or the browser input) without uploading anything. Must be called
 * synchronously inside the click handler. Cancelling calls neither handler.
 */
export function pickImage(handlers: { onPath: (path: string) => void; onFile: (file: File) => void; onError?: (err: unknown) => void }): void {
  if (inDesktopApp()) {
    void (async () => {
      try {
        const { open } = await import("@tauri-apps/plugin-dialog");
        const picked = await open({
          multiple: false,
          filters: [{ name: hu.editor.block.imageFilter, extensions: IMAGE_EXTENSIONS }],
        });
        if (typeof picked === "string" && picked) handlers.onPath(picked);
      } catch (err) {
        handlers.onError?.(err);
      }
    })();
    return;
  }
  const input = ensureBrowserImageInput();
  pendingFileHandler = handlers.onFile;
  input.value = "";
  input.click();
}

/**
 * Prompts the teacher to pick an image file and uploads it.
 * Calls `onBusy(true/false)` only while the upload itself is in flight (never while the OS file picker is open).
 */
export function pickAndUploadImage(handlers: {
  onUploaded: (fig: Figure) => void;
  onError: (err: unknown) => void;
  onBusy?: (busy: boolean) => void;
}): void {
  const run = (upload: () => Promise<Figure>) => {
    handlers.onBusy?.(true);
    void upload()
      .then(handlers.onUploaded, handlers.onError)
      .finally(() => handlers.onBusy?.(false));
  };
  pickImage({
    onPath: (path) => run(() => api.uploadImage(path)),
    onFile: (file) => run(() => uploadImageFile(file)),
    onError: handlers.onError,
  });
}
