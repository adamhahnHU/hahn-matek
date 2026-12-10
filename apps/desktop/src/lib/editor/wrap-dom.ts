/**
 * DOM side of text wrap around figures (ADR-026): measures the candidate blocks at the width of the column beside the
 * figure and runs the shared rule (`wrapSplit`), for both the live editor (decorations) and the static paper view
 * (`DocView`). Lengths are px; the figure width and the gap follow the sheet's scale (sheet width = 210 mm), so the
 * "does a 60 mm column fit" decision is the same as in print.
 */
import {
  ONE_COLUMN_MM,
  WRAP_GAP_MM,
  WRAP_MIN_TEXT_MM,
  firstBelow,
  maxWrapWidthMm,
  snapTextWidthMm,
  wrapSplit,
  type FigureSide,
  type UnitRef,
  type WrapRegion,
} from "./wrap-layout";

/** Paragraph spacing of the paper text (`p + p { margin-top: 0.45em }` in the editor and in DocView). */
const PAR_SPACING_EM = 0.45;
const A4_WIDTH_MM = 210;

/** Elements of one region, found by the caller (editor: `view.nodeDOM`, DocView: data attributes). */
export interface RegionDom {
  figure: HTMLElement;
  widthMm: number;
  /** One element per candidate unit (a block, or a list item `li`). */
  units: HTMLElement[];
}

/** The layout of one wrapped figure, ready to be shown. */
export interface WrapLayout {
  figure: number;
  side: FigureSide;
  figPx: number;
  gapPx: number;
  textPx: number;
  /** Units beside the figure. */
  beside: UnitRef[];
  /** The first unit below the figure (`clear`), or `null` at the end of the task. */
  below: UnitRef | null;
}

/** Pixels per millimetre of the sheet the element sits on (fallback: CSS px at 96 dpi). */
export function pxPerMm(el: Element): number {
  const sheet = el.closest(".hm-sheet");
  const w = sheet instanceof HTMLElement ? sheet.getBoundingClientRect().width : 0;
  return w > 0 ? w / A4_WIDTH_MM : 96 / 25.4;
}

/** The text width (mm) the element's text sits in: 170 mm, or one column of a two-column sheet. */
export function textWidthMmOf(root: Element): number {
  const w = root.getBoundingClientRect().width;
  return w > 0 ? snapTextWidthMm(w / pxPerMm(root)) : ONE_COLUMN_MM;
}

/** Answer spaces are printed below the figure, never measured with the text beside it. */
const NOT_MEASURED = "[data-inline-editor-answer], [data-part-answer], .hm-figbar";

function cleanClone(el: HTMLElement): HTMLElement {
  const c = el.cloneNode(true) as HTMLElement;
  for (const x of c.querySelectorAll(NOT_MEASURED)) x.remove();
  for (const x of [c, ...c.querySelectorAll<HTMLElement>("[data-hm-wrap-fig], [data-hm-wrap-beside], [data-hm-wrap-below]")]) {
    x.removeAttribute("data-hm-wrap-fig");
    x.removeAttribute("data-hm-wrap-beside");
    x.removeAttribute("data-hm-wrap-below");
  }
  return c;
}

/** True when a caption holds no text and no formula (an empty editor caption only shows a placeholder). */
function emptyCaption(el: Element): boolean {
  return (el.textContent ?? "").trim() === "" && !el.querySelector(".hm-mnode, .hm-math");
}

/** Height of the figure (image + caption) when shown `figPx` wide. */
function measureFigure(box: HTMLElement, fig: HTMLElement, figPx: number): number {
  const c = cleanClone(fig);
  c.style.width = `${figPx}px`;
  c.style.maxWidth = "none";
  c.style.margin = "0";
  c.style.float = "none";
  for (const cap of c.querySelectorAll(".hm-figcap")) if (emptyCaption(cap)) cap.remove();
  for (const inner of c.querySelectorAll<HTMLElement>(".hm-fignode, .hm-figcap")) inner.style.width = "100%";
  // A cloned image may not be decoded yet: give it the original's aspect ratio explicitly.
  const imgs = fig.querySelectorAll("img");
  c.querySelectorAll("img").forEach((img, i) => {
    const orig = imgs[i];
    const nw = orig?.naturalWidth || orig?.getBoundingClientRect().width || 0;
    const nh = orig?.naturalHeight || orig?.getBoundingClientRect().height || 0;
    if (nw > 0 && nh > 0) {
      img.style.width = "100%";
      img.style.height = `${(figPx * nh) / nw}px`;
    }
  });
  box.style.width = `${figPx}px`;
  box.appendChild(c);
  const h = c.getBoundingClientRect().height;
  c.remove();
  return h;
}

/** Height of a block (or list item, inside a copy of its list) at the column width. */
function measureUnit(box: HTMLElement, el: HTMLElement, colPx: number): number {
  box.style.width = `${colPx}px`;
  const c = cleanClone(el);
  let holder: HTMLElement = c;
  if (el.tagName === "LI" && el.parentElement) {
    holder = el.parentElement.cloneNode(false) as HTMLElement;
    holder.style.margin = "0";
    holder.appendChild(c);
  }
  c.style.margin = "0";
  box.appendChild(holder);
  const h = c.getBoundingClientRect().height;
  holder.remove();
  return h;
}

/**
 * Measures every region under `root` (the editor root or the DocView root) and returns the layouts of the figures
 * that wrap. `doms[i]` are the elements of `regions[i]` (`null`: not rendered, skipped).
 */
export function measureWrapLayouts(root: HTMLElement, regions: WrapRegion[], doms: (RegionDom | null)[]): WrapLayout[] {
  const parent = root.parentElement;
  if (!parent || regions.length === 0) return [];
  const textPx = root.getBoundingClientRect().width;
  if (textPx <= 0) return [];
  const scale = pxPerMm(root);
  const textMm = snapTextWidthMm(textPx / scale);
  const em = parseFloat(getComputedStyle(root).fontSize) || 16;
  const gapPx = WRAP_GAP_MM * scale;

  // A hidden copy of the root (same classes, so the same styles) to measure clones in.
  const box = root.cloneNode(false) as HTMLElement;
  for (const a of ["contenteditable", "role", "aria-label", "aria-multiline", "id", "tabindex"]) box.removeAttribute(a);
  box.setAttribute("aria-hidden", "true");
  Object.assign(box.style, {
    position: "absolute",
    left: "-10000px",
    top: "0",
    visibility: "hidden",
    pointerEvents: "none",
    display: "block",
    height: "auto",
    minHeight: "0",
  });
  parent.appendChild(box);
  try {
    const out: WrapLayout[] = [];
    regions.forEach((region, i) => {
      const dom = doms[i];
      if (!dom || dom.units.length !== region.units.length) return;
      // Too wide for a 60 mm column: print keeps the teacher's width and prints it unwrapped (the rule says no).
      // Too wide for a 60 mm column: print keeps the teacher's width and shows it unwrapped.
      if (dom.widthMm > maxWrapWidthMm(textMm)) return;
      const figPx = dom.widthMm * scale;
      const colPx = textPx - figPx - gapPx;
      const split = wrapSplit({
        textWidth: textMm * scale,
        figWidth: figPx,
        figHeight: measureFigure(box, dom.figure, figPx),
        gap: gapPx,
        minText: WRAP_MIN_TEXT_MM * scale,
        em,
        parSpacing: PAR_SPACING_EM * em,
        blocks: region.units.map((u, k) => ({ height: measureUnit(box, dom.units[k]!, colPx), endsRegion: u.endsRegion })),
      });
      if (!split.wrapped || split.beside === 0) return;
      out.push({
        figure: region.figure,
        side: region.side,
        figPx: Math.round(figPx * 10) / 10,
        gapPx: Math.round(gapPx * 10) / 10,
        textPx: Math.round(textPx),
        beside: region.units.slice(0, split.beside).map((u) => (u.item !== undefined ? { block: u.block, item: u.item } : { block: u.block })),
        below: firstBelow(region, split.beside),
      });
    });
    return out;
  } finally {
    box.remove();
  }
}

/** Attributes (data + inline CSS variables) that show a layout; the CSS lives in `editor.css`. */
export function figureWrapAttrs(l: WrapLayout): Record<string, string> {
  return {
    "data-hm-wrap-fig": l.side,
    style: `--hm-wrap-fig-w: ${l.figPx}px; --hm-wrap-gap: ${l.gapPx}px; --hm-wrap-text: ${l.textPx}px;`,
  };
}

export function besideWrapAttrs(l: WrapLayout): Record<string, string> {
  return { "data-hm-wrap-beside": l.side, style: `--hm-wrap-inset: ${l.figPx + l.gapPx}px;` };
}

export const BELOW_WRAP_ATTRS: Record<string, string> = { "data-hm-wrap-below": "" };

/** Stable key of a set of layouts (to skip redundant updates). */
export function layoutsKey(layouts: readonly WrapLayout[]): string {
  return JSON.stringify(layouts);
}

const WRAP_ATTRS = ["data-hm-wrap-fig", "data-hm-wrap-beside", "data-hm-wrap-below"];
const WRAP_VARS = ["--hm-wrap-fig-w", "--hm-wrap-gap", "--hm-wrap-text", "--hm-wrap-inset"];

/** Applies layouts straight to the DOM (static view); `find` maps a unit to its element. */
export function applyWrapDom(
  root: HTMLElement,
  layouts: readonly WrapLayout[],
  find: (u: UnitRef) => HTMLElement | null,
): void {
  for (const el of root.querySelectorAll<HTMLElement>(WRAP_ATTRS.map((a) => `[${a}]`).join(","))) {
    for (const a of WRAP_ATTRS) el.removeAttribute(a);
    for (const v of WRAP_VARS) el.style.removeProperty(v);
  }
  const set = (el: HTMLElement | null, attrs: Record<string, string>) => {
    if (!el) return;
    for (const [k, v] of Object.entries(attrs)) {
      if (k === "style") {
        for (const decl of v.split(";")) {
          const [name, value] = decl.split(":");
          if (name?.trim() && value) el.style.setProperty(name.trim(), value.trim());
        }
      } else el.setAttribute(k, v);
    }
  };
  for (const l of layouts) {
    set(find({ block: l.figure }), figureWrapAttrs(l));
    for (const u of l.beside) set(find(u), besideWrapAttrs(l));
    if (l.below) set(find(l.below), BELOW_WRAP_ATTRS);
  }
}
