<!--
  One Feladatbank card (SPEC §5.2, Addendum A.2): scannable metadata, 3 lines of statement, source line, and the
  prominent ÁTMÁSOLÁS A LAPRA button. Érettségi cards carry an ink left stripe + high-contrast metadata badge.
  Draggable (PROBLEM_DRAG_TYPE); dragging a selected card drags every selected problem.
-->
<script lang="ts">
  import BookCheck from "@lucide/svelte/icons/book-check";
  import Check from "@lucide/svelte/icons/check";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import ImageIcon from "@lucide/svelte/icons/image";
  import Plus from "@lucide/svelte/icons/plus";

  import type { ProblemCard } from "../bindings/ProblemCard";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { PROBLEM_DRAG_TYPE, type ProblemDragPayload } from "../dnd";
  import DocView from "../doc/DocView.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { difficultyHint, difficultyLabel, erettsegiBadge, sourceLine } from "./format";
  import ProblemDetails from "./ProblemDetails.svelte";
  import Stars from "./Stars.svelte";
  import { bank } from "./store.svelte";

  interface Props {
    card: ProblemCard;
    index: number;
    /** One exam paper is shown: the official number leads the card. */
    examPaper: boolean;
  }

  let { card, index, examPaper }: Props = $props();

  const selected = $derived(bank.selected.has(card.id));
  const expanded = $derived(bank.expanded.has(card.id));
  const copying = $derived(bank.copying.has(card.id));
  const copiedAt = $derived(bank.copiedAt.get(card.id));
  const badge = $derived(erettsegiBadge(card));
  let width = $state(0);
  /** Narrow pane (e.g. 1280 px window, 50/50 split): keep the footer on one line. */
  const narrow = $derived(width > 0 && width < 640);
  const onSheet = $derived.by(() => {
    void sheet.itemCount; // `originIds` may be a plain Set; the count changes whenever it does
    return sheet.originIds.has(card.id);
  });

  function onDragStart(e: DragEvent) {
    if (!e.dataTransfer) return;
    const ids = selected && bank.selected.size > 1 ? bank.orderedSelection() : [card.id];
    const payload: ProblemDragPayload = { ids };
    e.dataTransfer.setData(PROBLEM_DRAG_TYPE, JSON.stringify(payload));
    e.dataTransfer.effectAllowed = "copy";
    const ghost = document.createElement("div");
    ghost.textContent = hu.bank.drag.label(ids.length);
    ghost.style.cssText =
      "position:fixed;top:-1000px;left:-1000px;padding:6px 12px;border-radius:4px;border:1px solid #1e4a72;" +
      "background:#1e4a72;color:#fff;font:600 15px var(--font-ui);white-space:nowrap";
    document.body.appendChild(ghost);
    e.dataTransfer.setDragImage(ghost, 14, 14);
    setTimeout(() => ghost.remove(), 0);
  }

  function onBodyClick() {
    // Clicking the statement unfolds the card, unless the teacher is selecting text.
    if (window.getSelection()?.toString()) return;
    bank.toggleExpanded(card.id);
  }
</script>

<!-- Cards take part in the list's roving focus (↑/↓, Enter, Space, Ctrl+Enter are handled by ProblemList). -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<article
  data-card-index={index}
  tabindex={bank.focusIndex === index ? 0 : -1}
  draggable="true"
  aria-label={`${hu.bank.card.id(card.id)} ${badge ?? sourceLine(card)}`}
  class="relative rounded-card border transition-colors {selected ? 'border-primary bg-primary-subtle' : 'border-line bg-paper hover:border-line-strong'}"
  ondragstart={onDragStart}
  onfocus={() => (bank.focusIndex = index)}
>
  {#if badge}<span class="absolute inset-y-[-1px] left-[-1px] w-1.5 rounded-l-card bg-primary" aria-hidden="true"></span>{/if}

  <div class="flex items-start gap-3 py-2.5 pr-3 {badge ? 'pl-5' : 'pl-3'}">
    <div class="pt-1">
      <Checkbox checked={selected} hideLabel label={hu.bank.card.select(card.id)} onchange={() => bank.toggleSelected(card.id)} />
    </div>

    <div class="min-w-0 flex-1" bind:clientWidth={width}>
      <button
        type="button"
        class="hm-meta flex w-full flex-wrap items-center gap-x-2 gap-y-1 rounded-control text-left text-base text-ink"
        aria-expanded={expanded}
        onclick={() => bank.toggleExpanded(card.id)}
      >
        {#if examPaper && card.exam_number != null}
          <span class="mr-1 text-lg font-bold text-ink">{hu.bank.exam.taskNumber(card.exam_number)}</span>
        {/if}
        <span class="min-w-[3.5ch] text-sm text-ink-muted tabular-nums">{hu.bank.card.id(card.id)}</span>
        <span class="rounded-control border border-line bg-archive px-2 py-0.5 font-semibold text-ink">{hu.bank.card.grade(card.evfolyam)}</span>
        <span class="rounded-control border border-line bg-archive px-2 py-0.5 font-semibold text-ink" title={hu.bank.branches[card.temakor_fo]}>{hu.bank.branchShort[card.temakor_fo]}</span>
        <span class="hm-sep inline-flex items-center gap-1.5 text-sm text-ink-muted" title={difficultyHint(card.nehezseg)}>
          <Stars value={card.nehezseg} />
          <span class="sr-only">{hu.bank.difficultyStars(card.nehezseg)}</span>
          <span>{difficultyLabel(card.nehezseg)}</span>
        </span>
        {#if card.points != null}
          <span class="hm-sep text-sm text-ink-muted tabular-nums">{hu.bank.card.points(card.points)}</span>
        {/if}
        {#if card.figure_count > 0}
          <span class="hm-sep inline-flex items-center gap-1 text-sm text-ink-muted"><ImageIcon size={14} aria-hidden="true" />{hu.bank.card.figures(card.figure_count)}</span>
        {/if}
        {#if badge}
          <span class="rounded-control bg-ink px-2 py-0.5 text-sm font-semibold tracking-caps text-paper">{badge}</span>
        {/if}
      </button>

      {#if !expanded}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (keyboard: Enter on the card, or the header button) -->
        <div class="mt-1.5 cursor-pointer" onclick={onBodyClick}>
          <DocView doc={card.content_doc} clamp={3} hideFigures />
        </div>
      {:else}
        <ProblemDetails id={card.id} />
      {/if}

      <div class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-2">
        {#if !badge}<span class="min-w-0 truncate text-sm text-ink-muted">{sourceLine(card)}</span>{/if}
        {#if card.has_official_solution && !expanded}
          <span class="inline-flex items-center gap-1 rounded-control border border-line-strong px-1.5 text-sm font-semibold text-ink" title={hu.erettsegi.badgeTitle}><BookCheck size={14} aria-hidden="true" />{hu.erettsegi.badge}</span>
        {:else if card.has_solution && !expanded && !narrow}
          <span class="inline-flex items-center gap-1 text-sm text-ink-muted"><BookCheck size={14} aria-hidden="true" />{hu.bank.card.hasSolution}</span>
        {/if}
        <Button
          variant="ghost"
          icon={expanded ? ChevronUp : ChevronDown}
          label={expanded ? hu.bank.card.hideDetails : narrow ? hu.bank.card.detailsShort : hu.bank.card.details}
          title={hu.bank.card.details}
          aria-expanded={expanded}
          onclick={() => bank.toggleExpanded(card.id)}
        />
        <div class="ml-auto flex items-center gap-3">
          {#if copiedAt != null}
            <span class="inline-flex items-center gap-1 text-base font-semibold text-ok" role="status"><Check size={16} aria-hidden="true" />{hu.bank.card.copied(copiedAt)}</span>
          {:else if onSheet}
            <span class="text-sm text-ink-muted" title={hu.bank.card.alreadyOnSheetTitle}>{hu.bank.card.alreadyOnSheet}</span>
          {/if}
          <Button
            variant="primary"
            icon={Plus}
            label={copying ? hu.bank.card.copying : hu.bank.card.copy}
            title={hu.bank.card.copyTitle}
            disabled={copying}
            onclick={() => bank.copy(card.id)}
          />
        </div>
      </div>
    </div>
  </div>
</article>

<style>
  /* Secondary facts share one separator, so the row reads the same on every card. */
  .hm-sep::before {
    content: "·";
    margin-right: 0.5rem;
    color: var(--color-line-strong);
  }
</style>
