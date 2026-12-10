/**
 * Inline answer-space preview widgets inside the live Tiptap editor.
 *
 * When the teacher turns off "Válaszhely elrejtése szerkesztés közben", per-subpart answer spaces stay right inside
 * their `a)`, `b)`, `c)`, `d)`, … list items (and paragraph-based sub-part fallback) — matching the static paper view
 * identically instead of jumping to the bottom of the task.
 */
import { Extension } from "@tiptap/core";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Plugin, PluginKey, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { mount, unmount } from "svelte";

import type { AnswerBlock } from "../../bindings/AnswerBlock";
import type { AnswerSpace } from "../../bindings/AnswerSpace";
import { hu } from "../../i18n/hu";
import AnswerSpacePreview from "../answer/AnswerSpacePreview.svelte";

export interface InlineAnswerState {
  visible: boolean;
  blocks: AnswerBlock[];
  onOpen?: ((part: number, anchor: HTMLElement) => void) | undefined;
}

export const INLINE_ANSWERS_KEY = new PluginKey<InlineAnswerState>("hmInlineAnswers");

/** Detects a paragraph starting with `a) `, `b) `, … for the paragraph-based sub-part fallback. */
function paragraphSubpartLetter(node: PMNode): number | null {
  if (node.type.name !== "paragraph") return null;
  const text = node.textContent.trimStart();
  if (text.length < 2) return null;
  const code = text.charCodeAt(0);
  if (code < 97 || code > 122 || text[1] !== ")") return null;
  if (text.length > 2 && !/\s/.test(text[2]!)) return null;
  return code - 97;
}

/** Computes `(insertPos, partIndex)` pairs matching `DocView.svelte`'s exact sub-part placement. */
export function partWidgetPositions(doc: PMNode): { pos: number; part: number }[] {
  const out: { pos: number; part: number }[] = [];
  let partOffset = 0;

  doc.forEach((child, offset) => {
    if (child.type.name === "orderedList" && (child.attrs["type"] ?? "a") === "a" && child.childCount > 0) {
      let liOffset = offset + 1;
      child.forEach((li, _rel, idx) => {
        // Place right before the closing boundary of `listItem` so it renders inside `<li>`, identical to DocView.
        out.push({ pos: liOffset + li.nodeSize - 1, part: partOffset + idx });
        liOffset += li.nodeSize;
      });
      partOffset += child.childCount;
    }
  });

  if (out.length > 0) return out;

  // Paragraph-based `a) … / b) … / c) …` fallback (any count N >= 2).
  const starts: number[] = [];
  const blockEnds: number[] = [];
  let expected = 0;
  doc.forEach((child, offset, idx) => {
    blockEnds.push(offset + child.nodeSize);
    const letter = paragraphSubpartLetter(child);
    if (letter === expected) {
      starts.push(idx);
      expected += 1;
    }
  });
  if (starts.length < 2) return out;
  for (let i = 0; i < starts.length; i++) {
    const endBlockIdx = i + 1 < starts.length ? starts[i + 1]! - 1 : blockEnds.length - 1;
    const pos = blockEnds[endBlockIdx];
    if (pos !== undefined) out.push({ pos, part: i });
  }
  return out;
}

/** Positions (as in `partWidgetPositions`) of the sub-parts that have an answer space. */
export function answerEndPositions(doc: PMNode, blocks: readonly AnswerBlock[]): Set<number> {
  // Zero lines print nothing (the backend treats them as no answer space), so they do not end a wrap region.
  const prints = (b: AnswerBlock) => b.space.kind !== "none" && !(b.space.kind === "lines" && b.space.count <= 0);
  const parts = new Set(blocks.filter((b) => b.part !== null && prints(b)).map((b) => b.part));
  return new Set(partWidgetPositions(doc).filter((p) => parts.has(p.part)).map((p) => p.pos));
}

const mountedInstances = new WeakMap<HTMLElement, ReturnType<typeof mount>>();

function createAnswerWidget(space: AnswerSpace, part: number, onOpen?: (part: number, anchor: HTMLElement) => void): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "mt-1 mb-3.5 select-none";
  wrap.contentEditable = "false";
  wrap.dataset["partAnswer"] = String(part);
  wrap.dataset["inlineEditorAnswer"] = "";

  const hit = document.createElement("div");
  hit.className =
    "hm-answer-hit group/answer relative cursor-pointer rounded-control outline-offset-2 hover:outline hover:outline-1 hover:outline-primary";
  hit.style.setProperty("--mm", "calc(var(--sheet-w) / 210)");
  hit.setAttribute("role", "button");
  hit.tabIndex = -1;
  hit.title = hu.editor.answer.previewTitle;
  hit.setAttribute("aria-label", hu.editor.answer.previewTitle);

  hit.addEventListener("mousedown", (e) => {
    e.preventDefault();
    e.stopPropagation();
  });
  hit.addEventListener("click", (e) => {
    e.preventDefault();
    e.stopPropagation();
    onOpen?.(part, hit);
  });

  const inst = mount(AnswerSpacePreview, { target: hit, props: { space } });
  mountedInstances.set(wrap, inst);
  wrap.appendChild(hit);
  return wrap;
}

function destroyAnswerWidget(dom: Node): void {
  if (!(dom instanceof HTMLElement)) return;
  const inst = mountedInstances.get(dom);
  if (inst) {
    mountedInstances.delete(dom);
    void unmount(inst);
  }
}

function buildDecorations(doc: PMNode, state: InlineAnswerState): DecorationSet {
  if (!state.visible || state.blocks.length === 0) return DecorationSet.empty;
  const byPart = new Map<number, AnswerSpace>();
  for (const b of state.blocks) {
    if (b.part !== null && b.space.kind !== "none") byPart.set(b.part, b.space);
  }
  if (byPart.size === 0) return DecorationSet.empty;

  const decos: Decoration[] = [];
  for (const { pos, part } of partWidgetPositions(doc)) {
    const space = byPart.get(part);
    if (!space) continue;
    decos.push(
      Decoration.widget(pos, () => createAnswerWidget(space, part, state.onOpen), {
        side: 1,
        ignoreSelection: true,
        key: `part-${part}-${JSON.stringify(space)}`,
        destroy: destroyAnswerWidget,
      }),
    );
  }
  return DecorationSet.create(doc, decos);
}

/** Dispatches updated inline answer-space state into a live editor without affecting undo history. */
export function setInlineAnswers(
  tr: Transaction,
  next: InlineAnswerState,
): Transaction {
  return tr.setMeta(INLINE_ANSWERS_KEY, next).setMeta("addToHistory", false);
}

export const InlineAnswerSpaces = Extension.create<InlineAnswerState>({
  name: "inlineAnswerSpaces",

  addOptions() {
    return {
      visible: false,
      blocks: [],
      onOpen: undefined,
    };
  },

  addProseMirrorPlugins() {
    const initial: InlineAnswerState = {
      visible: this.options.visible,
      blocks: this.options.blocks,
      onOpen: this.options.onOpen,
    };
    return [
      new Plugin<InlineAnswerState>({
        key: INLINE_ANSWERS_KEY,
        state: {
          init: () => initial,
          apply: (tr, prev) => {
            const meta = tr.getMeta(INLINE_ANSWERS_KEY) as InlineAnswerState | undefined;
            return meta ?? prev;
          },
        },
        props: {
          decorations(state) {
            const cfg = INLINE_ANSWERS_KEY.getState(state);
            return cfg ? buildDecorations(state.doc, cfg) : DecorationSet.empty;
          },
        },
      }),
    ];
  },
});
