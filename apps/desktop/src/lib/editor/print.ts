/**
 * Printing the real document (not the UI): the rendered A4 page images are mounted in a print-only container
 * (`#hm-print`), the browser's print dialog opens, and the container is removed afterwards.
 * Works the same in the desktop app and in a browser; `printPages` takes its window / document so it can be tested.
 */

export const PRINT_ROOT_ID = "hm-print";

/** Print-only stylesheet: hides the whole app, shows the pages edge to edge, one image per sheet of paper. */
export const PRINT_CSS = `
#${PRINT_ROOT_ID} { display: none; }
@page { size: A4; margin: 0; }
@media print {
  html, body { height: auto !important; overflow: visible !important; margin: 0 !important; padding: 0 !important; background: #fff !important; }
  body > *:not(#${PRINT_ROOT_ID}) { display: none !important; }
  #${PRINT_ROOT_ID} { display: block !important; }
  #${PRINT_ROOT_ID} img { display: block; width: 210mm; height: 297mm; break-after: page; page-break-after: always; }
  #${PRINT_ROOT_ID} img:last-of-type { break-after: auto; page-break-after: auto; }
}
`;

/** Builds the container with one `<img>` per page; the caller appends it to `document.body`. */
export function buildPrintRoot(doc: Document, pages: readonly string[]): HTMLElement {
  const root = doc.createElement("div");
  root.id = PRINT_ROOT_ID;
  const style = doc.createElement("style");
  style.textContent = PRINT_CSS;
  root.appendChild(style);
  for (const src of pages) {
    const img = doc.createElement("img");
    img.src = src;
    img.alt = "";
    root.appendChild(img);
  }
  return root;
}

export interface PrintEnv {
  document: Document;
  print: () => void;
  addEventListener: (type: "afterprint", cb: () => void, opts?: { once?: boolean }) => void;
  removeEventListener: (type: "afterprint", cb: () => void) => void;
  setTimeout: (cb: () => void, ms: number) => unknown;
  clearTimeout: (id: unknown) => void;
}

export function browserEnv(): PrintEnv {
  return {
    document,
    print: () => window.print(),
    addEventListener: (t, cb, o) => window.addEventListener(t, cb, o),
    removeEventListener: (t, cb) => window.removeEventListener(t, cb),
    setTimeout: (cb, ms) => window.setTimeout(cb, ms),
    clearTimeout: (id) => window.clearTimeout(id as number),
  };
}

/** Removes a leftover container (e.g. from an interrupted print). */
export function removePrintRoot(doc: Document): void {
  doc.getElementById(PRINT_ROOT_ID)?.remove();
}

/** Waits until every page image is decoded, so the print dialog never shows blank sheets. */
async function imagesReady(root: HTMLElement): Promise<void> {
  const imgs = [...root.querySelectorAll("img")];
  await Promise.all(
    imgs.map(async (img) => {
      try {
        if (typeof img.decode === "function") await img.decode();
      } catch {
        /* a broken page still prints as blank rather than blocking the rest */
      }
    }),
  );
}

/** Safety net: some webviews never fire `afterprint`. */
const CLEANUP_AFTER_MS = 5 * 60 * 1000;

/**
 * Mounts the pages, opens the print dialog and removes the container once printing is over.
 * Resolves when the container has been removed.
 */
export async function printPages(pages: readonly string[], env: PrintEnv = browserEnv()): Promise<void> {
  if (pages.length === 0) return;
  removePrintRoot(env.document);
  const root = buildPrintRoot(env.document, pages);
  env.document.body.appendChild(root);
  await imagesReady(root);
  await new Promise<void>((resolve) => {
    let done = false;
    let timer: unknown = null;
    const finish = () => {
      if (done) return;
      done = true;
      env.removeEventListener("afterprint", finish);
      if (timer != null) env.clearTimeout(timer);
      root.remove();
      resolve();
    };
    env.addEventListener("afterprint", finish, { once: true });
    timer = env.setTimeout(finish, CLEANUP_AFTER_MS);
    try {
      env.print();
    } catch {
      finish();
    }
  });
}
