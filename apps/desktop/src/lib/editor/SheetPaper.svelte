<!--
  The paper of one version (the only one, or "A változat" …): header, task blocks, empty state, and the drop target for problems dragged from the
  Feladatbank (anywhere on the sheet, with an insertion line) as well as for drag-reordering blocks.
-->
<script lang="ts">
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import WandSparkles from "@lucide/svelte/icons/wand-sparkles";

  import { api } from "../api/commands";
  import { composer } from "../composer/composer.svelte";
  import type { SheetItem } from "../bindings/SheetItem";
  import Button from "../components/Button.svelte";
  import { PROBLEM_DRAG_TYPE, type ProblemDragPayload } from "../dnd";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import PaperHeader from "./PaperHeader.svelte";
  import ProblemBlock from "./ProblemBlock.svelte";

  const ITEM_DRAG_TYPE = "application/x-hahn-matek-sheet-item";

  let { group }: { group: number } = $props();

  const items = $derived(sheet.items(group));
  const layout = $derived(sheet.ws.doc.layout);
  const label = $derived(sheet.label(group));

  let list: HTMLElement | undefined = $state();
  /** Insertion gap (0 … items.length) while something is dragged over the sheet. */
  let gap: number | null = $state(null);
  let dragKind: "bank" | "item" | null = $state(null);
  let draggingId: string | null = $state(null);

  function kindOf(e: DragEvent): "bank" | "item" | null {
    const types = e.dataTransfer?.types ?? [];
    if (types.includes(ITEM_DRAG_TYPE)) return "item";
    if (types.includes(PROBLEM_DRAG_TYPE)) return "bank";
    return null;
  }

  function gapAt(y: number): number {
    if (!list) return items.length;
    const blocks = [...list.querySelectorAll<HTMLElement>(":scope > [data-item-id], :scope > * > [data-item-id]")];
    let g = 0;
    for (const b of blocks) {
      const r = b.getBoundingClientRect();
      if (y > r.top + r.height / 2) g++;
    }
    return g;
  }

  function onDragOver(e: DragEvent): void {
    const k = kindOf(e);
    if (!k) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = k === "bank" ? "copy" : "move";
    dragKind = k;
    gap = gapAt(e.clientY);
  }

  function onDragLeave(e: DragEvent): void {
    const to = e.relatedTarget as Node | null;
    if (!to || !(e.currentTarget as HTMLElement).contains(to)) {
      gap = null;
      dragKind = null;
    }
  }

  async function onDrop(e: DragEvent): Promise<void> {
    const k = kindOf(e);
    const at = gap ?? items.length;
    gap = null;
    dragKind = null;
    if (!k || !e.dataTransfer) return;
    e.preventDefault();
    if (k === "item") {
      const id = e.dataTransfer.getData(ITEM_DRAG_TYPE);
      if (id) sheet.moveToGap(group, id, at);
      return;
    }
    try {
      const payload = JSON.parse(e.dataTransfer.getData(PROBLEM_DRAG_TYPE)) as ProblemDragPayload;
      const problems = await Promise.all(payload.ids.map((id) => api.getProblem(id)));
      sheet.addManyFromBank(problems, at, group);
    } catch (err) {
      ui.toast("error", errorText(err));
    }
  }

  function onItemDragStart(e: DragEvent, item: SheetItem): void {
    if (!e.dataTransfer) return;
    e.dataTransfer.setData(ITEM_DRAG_TYPE, item.id);
    e.dataTransfer.effectAllowed = "move";
    const block = (e.target as HTMLElement).closest("[data-item-id]");
    if (block) e.dataTransfer.setDragImage(block, 24, 16);
    draggingId = item.id;
  }
</script>

{#snippet indicator()}
  <div class="relative h-0" aria-hidden="true">
    <div class="absolute inset-x-[-12px] -top-[9px] flex items-center gap-2">
      <span class="h-0.5 flex-1 bg-primary"></span>
      <span class="rounded-control bg-primary px-2 py-0.5 text-sm font-semibold text-on-primary">{hu.editor.drop.here}</span>
      <span class="h-0.5 flex-1 bg-primary"></span>
    </div>
  </div>
{/snippet}

<div
  class="hm-sheet relative transition-[outline-color]"
  class:hm-sheet-drop={dragKind === "bank"}
  role="region"
  aria-label={label ? hu.editor.tabs.version(label) : hu.editor.tabs.sheet}
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={(e) => void onDrop(e)}
>
  <!-- Empty sheet: the call to action comes first, so „Összeállítás kérés alapján” is visible without scrolling. -->
  {#if items.length === 0}
    <div
      class="mb-6 flex flex-col items-center gap-4 rounded-card border border-dashed px-6 py-6 text-center {dragKind
        ? 'border-primary bg-primary-subtle'
        : 'border-line-strong'}"
    >
      <div class="flex flex-wrap items-center justify-center gap-2">
        <Button variant="secondary" icon={FilePlus} label={hu.editor.actions.addBlank} onclick={() => sheet.addBlank(group)} />
        <Button variant="primary" icon={WandSparkles} label={hu.composer.button} title={hu.composer.buttonTitle} onclick={() => composer.show()} />
      </div>
      <p class="max-w-[30em] text-body text-ink">{dragKind ? hu.editor.drop.hint : hu.editor.empty.text}</p>
      {#if !dragKind}<p class="max-w-[30em] text-base text-ink-muted">{hu.composer.emptyHint}</p>{/if}
    </div>
  {/if}

  <PaperHeader ws={sheet.ws} {label} {group} />

  {#if items.length > 0}
    <div bind:this={list} class="mt-6 flex flex-col gap-7" class:hm-two-col={layout.two_columns} class:block={layout.two_columns}>
      {#each items as item, i (item.id)}
        <div class:opacity-40={draggingId === item.id} class:mb-7={layout.two_columns}>
          {#if gap === i}{@render indicator()}{/if}
          <ProblemBlock
            {group}
            {item}
            index={i}
            total={items.length}
            ondragstart={onItemDragStart}
            ondragend={() => {
              draggingId = null;
              gap = null;
              dragKind = null;
            }}
          />
        </div>
      {/each}
      {#if gap === items.length}<div class="-mt-3">{@render indicator()}</div>{/if}
    </div>
  {/if}
</div>

<style>
  .hm-sheet-drop {
    outline: 2px dashed var(--color-primary);
    outline-offset: 6px;
  }
</style>
