<!--
  One task on the paper: "1. feladat (6 pont)", statement (static or live editor), optional dotted answer lines
  (print preview), and an always-visible toolbar with labeled buttons. Group B blocks add the verification badge
  and "B-verzió újragenerálása".
-->
<script lang="ts">
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import Check from "@lucide/svelte/icons/check";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import GripVertical from "@lucide/svelte/icons/grip-vertical";
  import ImagePlus from "@lucide/svelte/icons/image-plus";
  import Pencil from "@lucide/svelte/icons/pencil";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import type { Snippet } from "svelte";

  import type { DiagramSpec } from "../bindings/DiagramSpec";
  import type { SheetItem } from "../bindings/SheetItem";
  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { editing } from "./editing.svelte";
  import EditableDoc from "./EditableDoc.svelte";
  import { newId, parsePoints, plain, type GroupKey } from "./sheet-logic";

  interface Props {
    group: GroupKey;
    item: SheetItem;
    index: number;
    total: number;
    answerLines: boolean;
    /** Drag handle started (internal reorder). */
    ondragstart?: (e: DragEvent, item: SheetItem) => void;
    ondragend?: () => void;
    /** Group B: regenerate this one item. */
    onregenerate?: (() => void) | undefined;
    regenerating?: boolean;
    /** Extra notice under the header (e.g. orphan B item). */
    notice?: Snippet;
    /** Group B mirrors group A's order: no Fel / Le there. */
    reorderable?: boolean;
  }

  let { group, item, index, total, answerLines, ondragstart, ondragend, onregenerate, regenerating = false, notice, reorderable = true }: Props = $props();

  const t = hu.editor.block;
  const p = hu.editor.paper;
  const g = hu.editor.groupB;

  let confirming = $state(false);
  let showReasons = $state(false);
  let pointsText = $state("");
  let pointsFocused = $state(false);
  let article: HTMLElement;

  const editingThis = $derived(sheet.isEditing(group, item.id, "content_doc"));
  const verification = $derived(item.verification);

  $effect(() => {
    if (!pointsFocused) pointsText = item.points == null ? "" : String(item.points);
  });

  function commitPoints(): void {
    sheet.setPoints(group, item.id, parsePoints(pointsText));
    pointsText = item.points == null ? "" : String(item.points);
  }

  function addFigure(): void {
    const id = item.id;
    const wasEditing = editingThis;
    ui.openDiagramStudio({
      initial: null,
      onSave: (raw: DiagramSpec) => {
        const spec = plain<DiagramSpec>(raw);
        const fig = { kind: "parametric" as const, id: newId(), spec, width_mm: null };
        if (wasEditing && sheet.isEditing(group, id, "content_doc") && editing.editor) {
          sheet.registerFigure(group, id, fig);
          editing.insertFigure(fig.id);
        } else {
          sheet.addFigure(group, id, fig);
        }
      },
    });
  }

  function move(delta: -1 | 1): void {
    sheet.move(group, item.id, delta);
    requestAnimationFrame(() => article?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  }
</script>

<article
  bind:this={article}
  class="hm-block group/block relative"
  data-item-id={item.id}
  data-hm-keep-editing={editingThis ? "" : undefined}
  aria-label={p.task(index + 1)}
>
  <header class="flex items-baseline gap-2">
    {#if ondragstart}
      <span
        class="hm-grip -ml-7 flex w-6 shrink-0 cursor-grab self-center text-line-strong transition-colors group-hover/block:text-ink-muted hover:text-ink"
        draggable="true"
        role="img"
        aria-label={t.drag}
        title={t.drag}
        ondragstart={(e) => ondragstart(e, item)}
        ondragend={() => ondragend?.()}
      >
        <GripVertical size={18} aria-hidden="true" />
      </span>
    {/if}
    <h3 class="font-paper text-lg font-bold text-ink">{p.task(index + 1)}</h3>
    <label class="inline-flex items-baseline font-paper text-lg text-ink" title={p.pointsTitle}>
      <span aria-hidden="true">(</span>
      <input
        class="hm-points rounded-control border border-transparent bg-transparent px-0 text-center font-paper text-lg text-ink tabular-nums hover:border-line focus:border-line-strong focus:bg-paper focus:px-1"
        style:width="{Math.max(1, pointsText.length)}ch"
        inputmode="numeric"
        placeholder="–"
        aria-label={p.pointsAria}
        bind:value={pointsText}
        onfocus={() => (pointsFocused = true)}
        onblur={() => {
          pointsFocused = false;
          commitPoints();
        }}
        onkeydown={(e) => {
          if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
        }}
      />
      <span>&nbsp;{p.pointsUnit})</span>
    </label>
    {#if item.meta.source_label}
      <span class="ml-1 truncate text-sm text-ink-muted" title={p.source}>{item.meta.source_label}</span>
    {/if}
    {#if reorderable}<span class="ml-auto flex shrink-0 gap-1 self-center">
      <Button variant="ghost" icon={ArrowUp} label={t.up} title={t.upTitle} disabled={index === 0} onclick={() => move(-1)} />
      <Button variant="ghost" icon={ArrowDown} label={t.down} title={t.downTitle} disabled={index === total - 1} onclick={() => move(1)} />
    </span>{/if}
  </header>

  {#if verification}
    <div class="mt-1 mb-1.5">
      {#if verification.status === "verified"}
        <span class="inline-flex items-center gap-1.5 text-sm text-ok" title={g.verifiedTitle}>
          <CircleCheck size={15} aria-hidden="true" />{g.verified}
        </span>
      {:else}
        <div class="rounded-control border border-warn-line bg-warn-bg px-3 py-1.5 text-warn-ink">
          <div class="flex flex-wrap items-center gap-2 text-base">
            <TriangleAlert size={16} aria-hidden="true" />
            <strong class="font-semibold">{g.manualCheck}</strong>
            <span class="text-sm">{g.attempts(verification.attempts)}</span>
            {#if verification.reasons_hu.length}
              <button type="button" class="ml-auto text-sm underline underline-offset-2" aria-expanded={showReasons} onclick={() => (showReasons = !showReasons)}>
                {showReasons ? g.hideReasons : g.showReasons}
              </button>
            {/if}
          </div>
          {#if showReasons}
            <ul class="mt-1 list-disc pl-6 text-base">
              {#each verification.reasons_hu as r, i (i)}<li>{r}</li>{/each}
            </ul>
          {/if}
        </div>
      {/if}
    </div>
  {/if}

  {@render notice?.()}

  <div class="mt-1">
    <EditableDoc {group} {item} field="content_doc" placeholder={t.emptyStatement} label={p.task(index + 1)} />
  </div>

  {#if answerLines && !editingThis}
    <div class="hm-lines mt-3" aria-hidden="true"><span></span><span></span><span></span></div>
  {/if}

  <div class="mt-2.5 flex min-h-9 flex-wrap items-center gap-1 border-t border-dashed border-line pt-2">
    {#if confirming}
      <span class="mr-2 text-base text-danger" role="alert">{t.confirmDelete}</span>
      <Button variant="danger" icon={Trash2} label={t.confirmYes} onclick={() => sheet.removeItem(group, item.id)} />
      <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirming = false)} />
    {:else}
      {#if editingThis}
        <Button variant="secondary" icon={Check} label={hu.editor.editing.finishBlock} title={hu.editor.editing.doneTitle} onclick={() => editing.commit()} />
      {:else}
        <Button variant="secondary" icon={Pencil} label={t.edit} title={t.editTitle} onclick={() => sheet.startEditing({ group, itemId: item.id, field: "content_doc" })} />
      {/if}
      <Button variant="secondary" icon={ImagePlus} label={t.addFigure} title={t.addFigureTitle} onclick={addFigure} />
      {#if onregenerate}
        <Button variant="secondary" icon={RefreshCw} label={t.regenerateB} title={t.regenerateBTitle} disabled={regenerating} onclick={onregenerate} />
      {/if}
      <span class="ml-auto"></span>
      <Button variant="ghost" icon={Trash2} label={t.delete} title={t.deleteTitle} onclick={() => (confirming = true)} />
    {/if}
  </div>
</article>

<style>
  .hm-lines {
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .hm-lines span {
    display: block;
    height: 2em;
    border-bottom: 1.5px dotted var(--color-line-strong);
  }
  .hm-points::placeholder {
    color: var(--color-ink-muted);
  }
</style>
