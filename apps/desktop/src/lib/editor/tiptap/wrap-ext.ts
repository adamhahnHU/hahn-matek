/**
 * Text wrap around figures in the live editor (ADR-026): the blocks that print beside a wrapped figure are shown
 * beside it, the rest full width below. Node decorations only (the document is untouched): the figure floats to its
 * side, the blocks beside it get a margin of figure width + gap, the first block below clears the float. The split is
 * the print rule (`wrapSplit`) over heights measured from the DOM, recomputed after document changes and resizes.
 */
import { Extension } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";

import { editing } from "../editing.svelte";
import {
  BELOW_WRAP_ATTRS,
  besideWrapAttrs,
  figureWrapAttrs,
  layoutsKey,
  measureWrapLayouts,
  type RegionDom,
  type WrapLayout,
} from "../wrap-dom";
import { wrapRegions, type FigureSide, type ScanBlock, type UnitRef } from "../wrap-layout";
import { INLINE_ANSWERS_KEY, answerEndPositions } from "./answer-preview-ext";
import { figureWidthMm } from "./figure-schema";

interface WrapState {
  key: string;
  decos: DecorationSet;
}

const WRAP_KEY = new PluginKey<WrapState>("hmFigureWrap");

/** Wrap side of a figure node: left/right with `wrap` on, and a figure that can be shown. */
export function figureWrapSide(node: PMNode): FigureSide | null {
  if (node.type.name !== "figure" || node.attrs["wrap"] !== true) return null;
  const align = node.attrs["align"];
  if (align !== "left" && align !== "right") return null;
  return editing.figureFor(String(node.attrs["ref"] ?? "")) ? align : null;
}

interface Scan {
  blocks: ScanBlock[];
  /** Position and size of every top-level block. */
  at: { pos: number; node: PMNode }[];
  /** Position and size of every list item, by block index. */
  items: Map<number, { pos: number; node: PMNode }[]>;
}

function scanDoc(doc: PMNode, ends: Set<number>): Scan {
  const blocks: ScanBlock[] = [];
  const at: Scan["at"] = [];
  const items: Scan["items"] = new Map();
  doc.forEach((child, offset, idx) => {
    at.push({ pos: offset, node: child });
    const type = child.type.name;
    if (type === "figure") {
      blocks.push({ type, wrapSide: figureWrapSide(child) });
    } else if (type === "orderedList") {
      const lis: { pos: number; node: PMNode }[] = [];
      let p = offset + 1;
      child.forEach((li) => {
        lis.push({ pos: p, node: li });
        p += li.nodeSize;
      });
      items.set(idx, lis);
      blocks.push({ type, items: lis.length, itemEnds: lis.map((l) => ends.has(l.pos + l.node.nodeSize - 1)) });
    } else {
      blocks.push({ type, endsRegion: ends.has(offset + child.nodeSize) });
    }
  });
  return { blocks, at, items };
}

function unitRange(scan: Scan, u: UnitRef): { from: number; to: number } | null {
  const it = u.item !== undefined ? scan.items.get(u.block)?.[u.item] : scan.at[u.block];
  return it ? { from: it.pos, to: it.pos + it.node.nodeSize } : null;
}

function computeLayouts(view: EditorView): { scan: Scan; layouts: WrapLayout[] } {
  const answers = INLINE_ANSWERS_KEY.getState(view.state);
  const scan = scanDoc(view.state.doc, answerEndPositions(view.state.doc, answers?.blocks ?? []));
  const regions = wrapRegions(scan.blocks);
  if (regions.length === 0) return { scan, layouts: [] };
  const domAt = (pos: number) => {
    const d = view.nodeDOM(pos);
    return d instanceof HTMLElement ? d : null;
  };
  const doms = regions.map((r): RegionDom | null => {
    const fig = scan.at[r.figure];
    const figure = fig ? domAt(fig.pos) : null;
    if (!fig || !figure) return null;
    const units: HTMLElement[] = [];
    for (const u of r.units) {
      const range = unitRange(scan, u);
      const el = range ? domAt(range.from) : null;
      if (!el) return null;
      units.push(el);
    }
    const ref = String(fig.node.attrs["ref"] ?? "");
    return { figure, widthMm: figureWidthMm(fig.node.attrs["widthMm"], editing.figureFor(ref)?.width_mm), units };
  });
  return { scan, layouts: measureWrapLayouts(view.dom, regions, doms) };
}

function decorationsFor(doc: PMNode, scan: Scan, layouts: WrapLayout[]): DecorationSet {
  const decos: Decoration[] = [];
  const add = (u: UnitRef, attrs: Record<string, string>) => {
    const r = unitRange(scan, u);
    if (r) decos.push(Decoration.node(r.from, r.to, attrs));
  };
  for (const l of layouts) {
    add({ block: l.figure }, figureWrapAttrs(l));
    for (const u of l.beside) add(u, besideWrapAttrs(l));
    if (l.below) add(l.below, BELOW_WRAP_ATTRS);
  }
  return DecorationSet.create(doc, decos);
}

export const FigureWrap = Extension.create({
  name: "figureWrap",

  addProseMirrorPlugins() {
    return [
      new Plugin<WrapState>({
        key: WRAP_KEY,
        state: {
          init: () => ({ key: "[]", decos: DecorationSet.empty }),
          apply: (tr, prev) => {
            const next = tr.getMeta(WRAP_KEY) as WrapState | undefined;
            if (next) return next;
            return tr.docChanged ? { key: prev.key, decos: prev.decos.map(tr.mapping, tr.doc) } : prev;
          },
        },
        props: {
          decorations: (state) => WRAP_KEY.getState(state)?.decos ?? DecorationSet.empty,
        },
        view: (view) => {
          let frame = 0;
          let timer: ReturnType<typeof setTimeout> | undefined;
          const run = () => {
            frame = 0;
            if (view.isDestroyed) return;
            const { scan, layouts } = computeLayouts(view);
            const key = layoutsKey(layouts);
            const cur = WRAP_KEY.getState(view.state);
            if (cur && cur.key === key) return;
            const decos = decorationsFor(view.state.doc, scan, layouts);
            view.dispatch(view.state.tr.setMeta(WRAP_KEY, { key, decos }).setMeta("addToHistory", false));
          };
          // Debounced: typing re-measures at most every 120 ms, after the browser has laid the text out.
          const schedule = () => {
            if (timer !== undefined) clearTimeout(timer);
            timer = setTimeout(() => {
              timer = undefined;
              if (!frame) frame = requestAnimationFrame(run);
            }, 120);
          };
          const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(schedule);
          ro?.observe(view.dom);
          const offFigures = editing.onFiguresChanged(schedule);
          // Images finish loading after the first layout.
          const onLoad = (e: Event) => {
            if (e.target instanceof HTMLImageElement) schedule();
          };
          view.dom.addEventListener("load", onLoad, true);
          schedule();
          return {
            update: (v, prev) => {
              if (!prev.doc.eq(v.state.doc) || INLINE_ANSWERS_KEY.getState(prev) !== INLINE_ANSWERS_KEY.getState(v.state)) {
                schedule();
              }
            },
            destroy: () => {
              if (timer !== undefined) clearTimeout(timer);
              if (frame) cancelAnimationFrame(frame);
              ro?.disconnect();
              offFigures();
              view.dom.removeEventListener("load", onLoad, true);
            },
          };
        },
      }),
    ];
  },
});
