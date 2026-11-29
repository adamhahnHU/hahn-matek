<!--
  The single live Tiptap editor (ADR-003): mounted only for the block being edited. Changes stream to the store
  (autosave never loses a half-written task); `[ Kész ]`, Esc or a click outside commits: the whole document is
  normalized by the backend once more and the block returns to its static paper view.
-->
<script lang="ts">
  import { Editor } from "@tiptap/core";
  import { onMount } from "svelte";

  import type { Figure } from "../bindings/Figure";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";
  import { editing } from "./editing.svelte";
  import { emptyDoc, toStoredDoc } from "./sheet-logic";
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
    label: string;
  }

  let { doc, figures, onchange, oncommit, oneditfigure, label }: Props = $props();

  let host: HTMLDivElement;
  let editor: Editor | null = null;
  let committed = false;

  $effect(() => {
    editing.setFigures(figures);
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
      extensions: sheetExtensions(),
      content: (doc ?? emptyDoc()) as Record<string, unknown>,
      autofocus: "end",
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
      },
      onUpdate: ({ editor: e }) => onchange(toStoredDoc(e.getJSON() as JsonValue)),
      // Deferred: a blur caused by removing the focused DOM fires while Svelte is updating (state writes are forbidden there).
      onTransaction: () => queueMicrotask(() => editing.refresh()),
    });
    editor = ed;
    editing.attach(ed);
    editing.onCommit = commit;
    editing.onEditFigure = oneditfigure;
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
