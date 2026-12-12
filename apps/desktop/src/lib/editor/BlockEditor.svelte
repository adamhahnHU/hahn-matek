<!--
  The single live Tiptap editor (ADR-003): mounted only for the block being edited. Changes stream to the store
  (autosave never loses a half-written task); `[ Kész ]`, Esc or a click outside commits: the whole document is
  normalized by the backend once more and the block returns to its static paper view.
-->
<script lang="ts">
  import { Editor } from "@tiptap/core";
  import { NodeSelection } from "@tiptap/pm/state";
  import { onMount } from "svelte";

  import type { AnswerBlock } from "../bindings/AnswerBlock";
  import type { Figure } from "../bindings/Figure";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";
  import { editing } from "./editing.svelte";
  import { emptyDoc, toEditorDoc, toStoredDoc } from "./sheet-logic";
  import { setInlineAnswers } from "./tiptap/answer-preview-ext";
  import { sheetExtensions } from "./tiptap/extensions";

  interface Props {
    doc: JsonValue | null;
    figures: Figure[];
    /** Live changes (debounced by the store's autosave). */
    onchange: (doc: JsonValue) => void;
    /** Final, normalized document; the host leaves edit mode. */
    oncommit: (doc: JsonValue) => void;
    /** Clicked a parametric figure inside the text. */
    oneditfigure: (ref: string) => void;
    /** „Átrajzolás szerkeszthető ábrává” on a picture; omitted = no such button. */
    onredrawfigure?: (ref: string) => void;
    /** Clicked the Eszköztár "Kép" button to pick & upload an external image. */
    onuploadimage?: (() => void) | undefined;
    /** Pasted or dropped an image file directly into the editor. */
    onimagefile?: ((file: File) => void) | undefined;
    /** If set, select this figure node immediately after mount so resize/align controls open in one click. */
    initialSelectFigure?: string | null;
    /** Per-subpart answer blocks rendered inline inside their `a)`, `b)`, … items while editing. */
    inlineAnswers?: AnswerBlock[];
    /** Whether inline per-subpart answer spaces should stay visible during edit mode. */
    showInlineAnswers?: boolean;
    /** Clicking an inline answer space opens its AnswerBar slot anchored around that space. */
    onopenanswerslot?: ((part: number, anchor: HTMLElement) => void) | undefined;
    label: string;
  }

  let {
    doc,
    figures,
    onchange,
    oncommit,
    oneditfigure,
    onredrawfigure,
    onuploadimage,
    onimagefile,
    initialSelectFigure = null,
    inlineAnswers = [],
    showInlineAnswers = false,
    onopenanswerslot,
    label,
  }: Props = $props();

  let host: HTMLDivElement;
  let editor: Editor | null = null;
  let committed = false;

  $effect(() => {
    editing.setFigures(figures);
  });

  $effect(() => {
    const visible = showInlineAnswers;
    const blocks = inlineAnswers;
    const onOpen = onopenanswerslot;
    if (!editor || editor.isDestroyed) return;
    editor.view.dispatch(setInlineAnswers(editor.state.tr, { visible, blocks, onOpen }));
  });

  function current(): JsonValue {
    return editor ? toStoredDoc(editor.getJSON() as JsonValue) : (doc ?? emptyDoc());
  }

  function commit(): void {
    if (committed) return;
    committed = true;
    const raw = current();
    oncommit(raw);
  }

  onMount(() => {
    const ed = new Editor({
      element: host,
      extensions: sheetExtensions({
        visible: showInlineAnswers,
        blocks: inlineAnswers,
        onOpen: onopenanswerslot,
      }),
      content: toEditorDoc(doc) as Record<string, unknown>,
      autofocus: initialSelectFigure ? false : "end",
      editorProps: {
        attributes: { class: "hm-editor", "aria-label": label, "aria-multiline": "true", role: "textbox", spellcheck: "true", lang: "hu" },
        handleKeyDown: (_view, e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            commit();
            return true;
          }
          return false;
        },
        handlePaste: (_view, event) => {
          if (!onimagefile) return false;
          const items = event.clipboardData?.items;
          if (!items) return false;
          for (const item of items) {
            if (item.type.startsWith("image/")) {
              const file = item.getAsFile();
              if (file) {
                event.preventDefault();
                onimagefile(file);
                return true;
              }
            }
          }
          return false;
        },
        handleDrop: (_view, event) => {
          if (!onimagefile) return false;
          const file = [...(event.dataTransfer?.files ?? [])].find((f) => f.type.startsWith("image/"));
          if (!file) return false;
          event.preventDefault();
          onimagefile(file);
          return true;
        },
      },
      onUpdate: ({ editor: e }) => onchange(toStoredDoc(e.getJSON() as JsonValue)),
      // Deferred: a blur caused by removing the focused DOM fires while Svelte is updating (state writes are forbidden there).
      onTransaction: () => queueMicrotask(() => editing.refresh()),
    });
    editor = ed;
    editing.attach(ed);
    editing.onCommit = commit;
    editing.onEditFigure = oneditfigure;
    editing.onRedrawFigure = onredrawfigure ?? null;
    editing.onUploadImage = onuploadimage ?? null;

    if (initialSelectFigure) {
      let foundPos: number | null = null;
      ed.state.doc.descendants((node, pos) => {
        if (foundPos == null && node.type.name === "figure" && node.attrs["ref"] === initialSelectFigure) {
          foundPos = pos;
          return false;
        }
        // A figure inside a row: select the whole row (it holds the "Szétbontás" control).
        if (foundPos == null && node.type.name === "figureRow") {
          let hit = false;
          node.forEach((item) => {
            if (item.attrs["ref"] === initialSelectFigure) hit = true;
          });
          if (hit) {
            foundPos = pos;
            return false;
          }
        }
        return undefined;
      });
      if (foundPos !== null) {
        const tr = ed.state.tr.setSelection(NodeSelection.create(ed.state.doc, foundPos));
        ed.view.dispatch(tr);
        ed.view.focus();
      }
    }

    return () => {
      // Unmounted without an explicit commit (tab switch, sheet switch): keep what was typed.
      if (!committed) {
        committed = true;
        onchange(current());
      }
      editing.detach(ed);
      ed.destroy();
      editor = null;
    };
  });
</script>

<div class="hm-editor-host" data-hm-editing bind:this={host}></div>
