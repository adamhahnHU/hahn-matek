<!--
  One task on the paper: "1. feladat (6 pont)", statement (static or live editor), optional dotted answer lines
  (print preview), and an always-visible toolbar with labeled buttons. Group B blocks add the verification badge
  and "B-verzió újragenerálása".
-->
<script lang="ts">
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import ArrowLeftRight from "@lucide/svelte/icons/arrow-left-right";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import Check from "@lucide/svelte/icons/check";
  import ChevronLeft from "@lucide/svelte/icons/chevron-left";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import GripVertical from "@lucide/svelte/icons/grip-vertical";
  import ImagePlus from "@lucide/svelte/icons/image-plus";
  import Info from "@lucide/svelte/icons/info";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import Smartphone from "@lucide/svelte/icons/smartphone";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import Upload from "@lucide/svelte/icons/upload";
  import type { Snippet } from "svelte";

  import type { AnswerSpace } from "../bindings/AnswerSpace";
  import type { DiagramSpec } from "../bindings/DiagramSpec";
  import type { Figure } from "../bindings/Figure";
  import type { RedrawFallback } from "../bindings/RedrawFallback";
  import type { SheetItem } from "../bindings/SheetItem";
  import type { VariantMode } from "../bindings/VariantMode";
  import Button from "../components/Button.svelte";
  import { composer } from "../composer/composer.svelte";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { current, isOnVariant } from "../variants/variants-logic";
  import { variants } from "../variants/variants.svelte";
  import AnswerBar from "./answer/AnswerBar.svelte";
  import AnswerSpacePreview from "./answer/AnswerSpacePreview.svelte";
  import { partCount } from "./answer-parts";
  import EditableDoc from "./EditableDoc.svelte";
  import PhotoFigurePlaceholder from "./PhotoFigurePlaceholder.svelte";
  import { editing } from "./editing.svelte";
  import { newId, parsePoints, plain, stepPoints, type GroupKey } from "./sheet-logic";
  import { pickAndUploadImage } from "./upload-image";

  interface Props {
    group: GroupKey;
    item: SheetItem;
    index: number;
    total: number;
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

  let { group, item, index, total, ondragstart, ondragend, onregenerate, regenerating = false, notice, reorderable = true }: Props = $props();

  const t = hu.editor.block;
  const p = hu.editor.paper;
  const g = hu.editor.versions;
  /** What the paper shows: the task's own layout, else the sheet's default as one space at the end. */
  const answerBlocks = $derived(item.answers ?? [{ part: null, space: sheet.defaultAnswer }]);
  const parts = $derived(partCount(item.content_doc));
  const endBlocks = $derived(answerBlocks.filter((b) => (b.part === null || b.part >= parts) && b.space.kind !== "none"));
  const slotOf = (j: number) => answerBlocks.find((b) => b.part === j && b.space.kind !== "none");

  let answerBar: AnswerBar | undefined = $state();

  /** Clicking a space on the paper opens its AnswerBar picker anchored right around the clicked answer space. */
  function openSlot(part: number | null, anchor?: HTMLElement | null): void {
    answerBar?.open(part, anchor ?? null);
  }

  let confirming = $state(false);
  let showReasons = $state(false);
  let menuOpen = $state(false);
  let uploadingImage = $state(false);
  let pointsText = $state("");
  let pointsFocused = $state(false);
  let article: HTMLElement;

  const editingThis = $derived(sheet.isEditing(group, item.id, "content_doc"));
  const showAnswerNow = $derived(!editingThis || !printPrefs.prefs.hide_answer_while_editing);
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
      context: item.content_doc,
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

  function uploadImage(): void {
    if (uploadingImage) return;
    const id = item.id;
    const wasEditing = editingThis;
    pickAndUploadImage({
      onBusy: (busy) => (uploadingImage = busy),
      onUploaded: (fig) => {
        if (wasEditing && sheet.isEditing(group, id, "content_doc") && editing.editor) {
          sheet.registerFigure(group, id, fig);
          editing.insertFigure(fig.id);
        } else {
          sheet.addFigure(group, id, fig);
        }
        ui.toast("ok", t.imageUploaded);
      },
      onError: () => ui.toast("error", t.imageUploadFailed),
    });
  }

  /** „Ábra fotóról”: a placeholder under the statement waits for a photo; the figure lands at the same spot. */
  let photoPlaceholder = $state(false);

  function insertPhotoFigure(fig: Figure, fallback: RedrawFallback | null): void {
    photoPlaceholder = false;
    const id = item.id;
    if (sheet.isEditing(group, id, "content_doc") && editing.editor) {
      sheet.registerFigure(group, id, fig);
      editing.insertFigure(fig.id);
    } else {
      sheet.addFigure(group, id, fig);
    }
    const f = hu.editor.photoFigure;
    if (fallback) ui.toast("info", f.fallback[fallback]);
    else ui.toast("ok", f.inserted);
  }

  const track = $derived(variants.track(item.id));
  const varBusy = $derived(!!variants.busy[item.id]);
  const entry = $derived(track ? current(track) : null);

  /** A variant of a hand-edited card needs a yes first: it starts from the original and would drop the edits. */
  let confirmVariant: VariantMode | null = $state(null);

  function makeVariant(mode: VariantMode, confirmed = false): void {
    menuOpen = false;
    if (editingThis) editing.commit();
    if (!sheet.isGenerated(group) && sheet.edited[item.id] && !confirmed) {
      confirmVariant = mode;
      return;
    }
    confirmVariant = null;
    void variants.make(group, item.id, mode);
  }

  function selectVariant(idx: number): void {
    if (editingThis) editing.commit();
    variants.select(item.id, idx);
  }

  function stepVariant(delta: -1 | 1): void {
    if (editingThis) editing.commit();
    variants.step(item.id, delta);
  }

  function removeCurrentVariant(): void {
    if (!track || track.cursor < 0) return;
    if (editingThis) editing.commit();
    variants.remove(item.id, track.cursor);
  }

  function onMenuKey(e: KeyboardEvent): void {
    if (e.key === "Escape") menuOpen = false;
  }

  function move(delta: -1 | 1): void {
    sheet.move(group, item.id, delta);
    requestAnimationFrame(() => article?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (menuOpen && !(e.target as Element | null)?.closest?.(`[data-item-id="${item.id}"] .hm-variant`)) menuOpen = false;
  }}
/>

{#snippet previewOf(space: AnswerSpace, part: number | null)}
  <div
    class="hm-answer-hit group/answer relative cursor-pointer rounded-control outline-offset-2 hover:outline hover:outline-1 hover:outline-primary"
    style="--mm: calc(var(--sheet-w) / 210)"
    role="button"
    tabindex="0"
    title={hu.editor.answer.previewTitle}
    aria-label={hu.editor.answer.previewTitle}
    onclick={(e) => {
      e.stopPropagation();
      openSlot(part, e.currentTarget as HTMLElement);
    }}
    onkeydown={(e) => {
      e.stopPropagation();
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        openSlot(part, e.currentTarget as HTMLElement);
      }
    }}
  >
    <AnswerSpacePreview {space} />
  </div>
{/snippet}

{#snippet partAnswer(j: number)}
  {@const b = slotOf(j)}
  {#if b}
    <div class="mt-1 mb-3.5" data-part-answer={j}>
      {@render previewOf(b.space, j)}
    </div>
  {/if}
{/snippet}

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
    <h3 class="shrink-0 whitespace-nowrap font-paper text-lg font-bold text-ink">{p.task(index + 1)}</h3>
    <label class="inline-flex items-baseline font-paper text-lg text-ink" title={p.pointsTitle}>
      <span aria-hidden="true">(</span>
      <input
        class="hm-points mx-0 min-w-[1.4ch] rounded-control border border-transparent bg-transparent px-0.5 py-0 text-center font-paper text-lg font-bold text-ink tabular-nums hover:border-line focus:border-primary focus:bg-paper"
        type="text"
        inputmode="numeric"
        maxlength="3"
        autocomplete="off"
        placeholder="–"
        aria-label={p.pointsAria}
        bind:value={pointsText}
        onfocus={(e) => {
          pointsFocused = true;
          e.currentTarget.select();
        }}
        oninput={(e) => {
          pointsText = e.currentTarget.value.replace(/\D/g, "");
        }}
        onblur={() => {
          pointsFocused = false;
          commitPoints();
        }}
        onkeydown={(e) => {
          if (e.key === "Enter") (e.currentTarget as HTMLInputElement).blur();
          else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
            e.preventDefault();
            const next = stepPoints(parsePoints(pointsText), e.key === "ArrowUp" ? 1 : -1);
            pointsText = next === null ? "" : String(next);
            sheet.setPoints(group, item.id, next);
            e.currentTarget.select();
          }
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
    <EditableDoc
      {group}
      {item}
      field="content_doc"
      placeholder={t.emptyStatement}
      label={p.task(index + 1)}
      partSlot={editingThis ? undefined : partAnswer}
      inlineAnswers={answerBlocks}
      showInlineAnswers={!printPrefs.prefs.hide_answer_while_editing}
      onopenanswerslot={(part, anchor) => openSlot(part, anchor)}
    />
    {#if photoPlaceholder}
      <PhotoFigurePlaceholder onfigure={insertPhotoFigure} onclose={() => (photoPlaceholder = false)} />
    {/if}
  </div>

  {#if showAnswerNow}
    {#each endBlocks as b, i (i)}
      {@render previewOf(b.space, null)}
    {/each}
  {/if}

  {#if varBusy}
    <p class="mt-2 inline-flex items-center gap-2 text-base text-ink-muted" role="status"><LoaderCircle size={15} class="hm-spin" aria-hidden="true" />{hu.variant.working}</p>
  {/if}
  {#if entry?.staticFigureWarning}
    <p class="mt-2 flex items-center gap-2 rounded-control border border-warn-line bg-warn-bg px-3 py-1.5 text-base text-warn-ink" role="alert">
      <TriangleAlert size={16} aria-hidden="true" />{hu.variant.staticFigure}
    </p>
  {/if}
  {#if confirmVariant}
    <div class="mt-2 flex flex-wrap items-center gap-2 rounded-control border border-warn-line bg-warn-bg px-3 py-1.5 text-warn-ink" role="alert">
      <TriangleAlert size={16} aria-hidden="true" />
      <span class="flex-1 text-base">{hu.variant.editedConfirm}</span>
      <Button variant="secondary" label={hu.variant.editedYes} onclick={() => confirmVariant && makeVariant(confirmVariant, true)} />
      <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirmVariant = null)} />
    </div>
  {/if}
  {#if track}
    <div class="mt-2 flex flex-wrap items-center gap-1.5 rounded-control border border-line bg-archive px-2.5 py-1.5" role="group" aria-label={hu.variant.barLabel}>
      <div class="flex flex-wrap items-center gap-1" role="tablist" aria-label={hu.variant.barLabel}>
        <button
          type="button"
          class="inline-flex h-7 items-center gap-0.5 rounded-control border border-line bg-paper px-2 text-sm text-ink transition-colors hover:border-primary hover:text-primary disabled:opacity-40"
          disabled={varBusy || track.cursor <= -1}
          title={hu.variant.prev}
          aria-label={hu.variant.prev}
          onclick={() => stepVariant(-1)}
        >
          <ChevronLeft size={14} aria-hidden="true" />
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={track.cursor === -1}
          class="h-7 rounded-control border px-2.5 text-sm font-medium transition-colors {track.cursor === -1 ? 'border-primary bg-primary text-on-primary' : 'border-line bg-paper text-ink hover:border-primary hover:text-primary'}"
          disabled={varBusy}
          onclick={() => selectVariant(-1)}
        >
          {hu.variant.originalChip}
        </button>
        {#each track.variants as _v, i (i)}
          <button
            type="button"
            role="tab"
            aria-selected={track.cursor === i}
            class="h-7 rounded-control border px-2.5 text-sm font-medium transition-colors {track.cursor === i ? 'border-primary bg-primary text-on-primary' : 'border-line bg-paper text-ink hover:border-primary hover:text-primary'}"
            disabled={varBusy}
            onclick={() => selectVariant(i)}
          >
            {hu.variant.variantChip(i + 1)}
          </button>
        {/each}
        <button
          type="button"
          class="inline-flex h-7 items-center gap-0.5 rounded-control border border-line bg-paper px-2 text-sm text-ink transition-colors hover:border-primary hover:text-primary disabled:opacity-40"
          disabled={varBusy || track.cursor >= track.variants.length - 1}
          title={hu.variant.next}
          aria-label={hu.variant.next}
          onclick={() => stepVariant(1)}
        >
          <ChevronRight size={14} aria-hidden="true" />
        </button>
      </div>
      <span class="ml-auto flex flex-wrap items-center gap-1">
        <Button variant="secondary" icon={RefreshCw} loading={varBusy} label={hu.variant.newVariant} disabled={varBusy} onclick={() => makeVariant(track.mode)} />
        <Button
          variant="secondary"
          icon={Plus}
          loading={!!variants.savingBank[item.id]}
          label={variants.savingBank[item.id] ? hu.variant.saving : hu.variant.saveBank}
          disabled={varBusy || !!variants.savingBank[item.id] || !isOnVariant(track)}
          onclick={() => void variants.saveToBank(item.id)}
        />
        {#if isOnVariant(track)}
          <Button variant="ghost" icon={Trash2} label={hu.variant.removeVariant} disabled={varBusy} onclick={removeCurrentVariant} />
        {/if}
      </span>
    </div>
  {/if}

  {#if !confirming}<AnswerBar bind:this={answerBar} {group} {item} {parts} />{/if}
  {#if (item.unreadable_answers ?? 0) > 0}
    <p class="mt-1.5 flex items-start gap-1.5 text-sm text-ink-muted" role="status" data-unreadable-answers>
      <Info size={15} aria-hidden="true" class="mt-0.5 shrink-0" />
      <span>{hu.editor.answer.unreadable(item.unreadable_answers ?? 0)}</span>
    </p>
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
      <Button variant="secondary" icon={Smartphone} label={t.photoFigure} title={t.photoFigureTitle} disabled={photoPlaceholder} onclick={() => (photoPlaceholder = true)} />
      <Button variant="secondary" icon={Upload} loading={uploadingImage} label={t.uploadImage} title={t.uploadImageTitle} disabled={uploadingImage} onclick={uploadImage} />
      <span class="hm-variant relative inline-flex" onkeydown={onMenuKey} role="presentation">
        <Button
          variant="secondary"
          icon={RefreshCw}
          loading={varBusy}
          label={hu.variant.button}
          title={hu.variant.buttonTitle}
          aria-haspopup="menu"
          aria-expanded={menuOpen}
          disabled={varBusy}
          onclick={() => (menuOpen = !menuOpen)}
        />
        {#if menuOpen}
          <div class="absolute top-full left-0 z-20 mt-1 flex w-max flex-col rounded-card border border-line-strong bg-paper p-1 shadow-paper" role="menu" aria-label={hu.variant.menuLabel}>
            <button type="button" role="menuitem" class="rounded-control px-3 py-1.5 text-left text-base text-ink hover:bg-primary-subtle" onclick={() => makeVariant("numbers_only")}>{hu.variant.numbersOnly}</button>
            <button type="button" role="menuitem" class="rounded-control px-3 py-1.5 text-left text-base text-ink hover:bg-primary-subtle" onclick={() => makeVariant("story_and_numbers")}>{hu.variant.storyAndNumbers}</button>
          </div>
        {/if}
      </span>
      {#if !sheet.isGenerated(group) && composer.offersSwap(item.id)}
        {@const swappable = composer.canSwap(item.id)}
        <Button
          variant="secondary"
          icon={ArrowLeftRight}
          loading={!!composer.swapBusy[item.id]}
          label={hu.composer.swap}
          title={swappable ? hu.composer.swapTitle : hu.composer.swapEditedTitle}
          disabled={!swappable || !!composer.swapBusy[item.id]}
          onclick={() => void composer.swap(item.id)}
        />
      {/if}
      {#if onregenerate}
        <Button variant="secondary" icon={RefreshCw} loading={regenerating} label={t.regenerateB} title={t.regenerateBTitle} disabled={regenerating} onclick={onregenerate} />
      {/if}
      <span class="ml-auto"></span>
      <Button variant="ghost" icon={Trash2} label={t.delete} title={t.deleteTitle} onclick={() => (confirming = true)} />
    {/if}
  </div>
</article>

<style>
  .hm-variant :global(button) {
    transition:
      border-color 120ms,
      color 120ms;
  }
  .hm-block:hover .hm-variant > :global(button:not(:disabled)),
  .hm-variant:focus-within > :global(button) {
    border-color: var(--color-primary);
    color: var(--color-primary);
  }
  /* Grows with the digits, so "(8 pont)" reads as one phrase instead of a wide centred box. */
  .hm-points {
    field-sizing: content;
  }
  .hm-points::placeholder {
    color: var(--color-ink-muted);
  }
</style>
