<!--
  A task statement outside the sheet (inbox review, Word import): static view until clicked, then the one live
  editor with the Matematikai Eszköztár above it. Same components as the sheet, no formula source ever shown.
-->
<script lang="ts">
  import Pencil from "@lucide/svelte/icons/pencil";

  import type { Figure } from "../bindings/Figure";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";
  import DocView from "../doc/DocView.svelte";
  import { normalizeDocSafe } from "../editor/actions";
  import BlockEditor from "../editor/BlockEditor.svelte";
  import { editing } from "../editor/editing.svelte";
  import MathRibbon from "../editor/MathRibbon.svelte";
  import { isDocEmpty } from "../editor/sheet-logic";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";

  interface Props {
    doc: JsonValue;
    figures?: Figure[];
    label: string;
    placeholder: string;
    onchange: (doc: JsonValue) => void;
  }

  let { doc, figures = [], label, placeholder, onchange }: Props = $props();
  let active = $state(false);
  const empty = $derived(isDocEmpty(doc));

  function start(): void {
    // One live editor at a time: finish a block that is open on the sheet first.
    if (editing.editor) editing.commit();
    if (sheet.editing) sheet.stopEditing();
    active = true;
  }

  async function commit(raw: JsonValue): Promise<void> {
    onchange(raw);
    active = false;
    const norm = await normalizeDocSafe(raw);
    if (JSON.stringify(norm) !== JSON.stringify(raw)) onchange(norm);
  }
</script>

{#if active}
  <div class="rounded-control border border-line-strong">
    <MathRibbon />
    <div class="px-3 py-2">
      <BlockEditor {doc} {figures} {label} {onchange} oncommit={(d) => void commit(d)} oneditfigure={() => {}} />
    </div>
  </div>
{:else}
  <div
    class="group/doc relative cursor-text rounded-control border border-line bg-paper px-3 py-2 transition-colors hover:border-primary"
    role="button"
    tabindex="0"
    title={hu.editor.block.clickToEdit}
    aria-label="{label} — {hu.editor.block.clickToEdit}"
    onclick={start}
    onkeydown={(e) => {
      if (e.key === "Enter" || e.key === "F2") {
        e.preventDefault();
        start();
      }
    }}
  >
    {#if empty}
      <p class="text-body text-ink-muted italic">{placeholder}</p>
    {:else}
      <DocView {doc} {figures} variant="paper" />
    {/if}
    <span class="mt-1 inline-flex items-center gap-1 text-sm text-ink-muted"><Pencil size={13} aria-hidden="true" />{hu.editor.block.clickToEdit}</span>
  </div>
{/if}
