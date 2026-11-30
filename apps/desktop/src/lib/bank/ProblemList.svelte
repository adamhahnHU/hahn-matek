<!--
  Virtualized Feladatbank list (@tanstack/svelte-virtual, dynamic row heights via measureElement). Pages of 100
  cards load on demand as rows come into view; exam-part dividers are rows of the same virtual list.
  Keyboard: ↑/↓ move between cards, Enter unfolds, Space selects, Ctrl+Enter copies to the sheet.
-->
<script lang="ts">
  import { createVirtualizer } from "@tanstack/svelte-virtual";
  import { tick, untrack } from "svelte";
  import { get } from "svelte/store";

  import { hu } from "../i18n/hu";
  import CardSkeleton from "./CardSkeleton.svelte";
  import ProblemCardView from "./ProblemCardView.svelte";
  import { bank } from "./store.svelte";

  let scrollEl: HTMLDivElement | null = $state(null);

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scrollEl,
    estimateSize: (i) => (bank.rows?.[i]?.kind === "divider" ? 48 : 196),
    overscan: 6,
  });

  const examPaper = $derived(bank.ordering === "exam_paper");
  const vitems = $derived($virtualizer.getVirtualItems());

  function cardIndexOfRow(row: number): number | null {
    const r = bank.rows ? bank.rows[row] : { kind: "card" as const, index: row };
    return r && r.kind === "card" ? r.index : null;
  }

  function rowOfCard(card: number): number {
    return bank.rows ? bank.rows.findIndex((r) => r.kind === "card" && r.index === card) : card;
  }

  let lastVersion = -1;

  // New result set → new row count, fresh measurements, back to the top.
  $effect(() => {
    const count = bank.rowCount;
    const version = bank.resultVersion;
    untrack(() => {
      const v = get(virtualizer);
      v.setOptions({ count });
      if (version !== lastVersion) {
        lastVersion = version;
        v.measure();
        v.scrollToOffset(0);
        void tick().then(remeasureMounted);
      }
    });
  });

  // Load the pages under (and just beyond) the visible rows.
  $effect(() => {
    if (!vitems.length) return;
    const first = cardIndexOfRow(vitems[0]!.index) ?? 0;
    const last = cardIndexOfRow(vitems[vitems.length - 1]!.index) ?? first;
    untrack(() => bank.ensureRange(first, last + 30));
  });

  /**
   * Every row is measured on mount AND whenever its content changes (unfold, Megoldás, skeleton -> card, font load).
   * Re-measuring is idempotent; the virtualizer's own cache is never trusted after a content change.
   */
  function measure(node: HTMLDivElement) {
    get(virtualizer).measureElement(node);
    const ro = new ResizeObserver(() => get(virtualizer).measureElement(node));
    ro.observe(node);
    return {
      destroy() {
        ro.disconnect();
      },
    };
  }

  /** Re-measures every mounted row (after the cache was cleared the rows may not resize, so no observer fires). */
  function remeasureMounted() {
    const v = get(virtualizer);
    scrollEl?.querySelectorAll<HTMLDivElement>("[data-index]").forEach((n) => v.measureElement(n));
  }

  async function focusCard(card: number) {
    const total = bank.total;
    if (total === 0) return;
    const target = Math.max(0, Math.min(total - 1, card));
    bank.focusIndex = target;
    get(virtualizer).scrollToIndex(rowOfCard(target), { align: "auto" });
    for (let attempt = 0; attempt < 4; attempt++) {
      await tick();
      await new Promise((r) => requestAnimationFrame(r));
      const el = scrollEl?.querySelector<HTMLElement>(`[data-card-index="${target}"]`);
      if (el) {
        el.focus({ preventScroll: true });
        el.scrollIntoView({ block: "nearest" });
        return;
      }
    }
  }

  function onKeyDown(e: KeyboardEvent) {
    const article = (e.target as HTMLElement).closest<HTMLElement>("article[data-card-index]");
    const onCard = article === e.target;
    const index = article ? Number(article.dataset["cardIndex"]) : bank.focusIndex;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if (!article) return;
      e.preventDefault();
      void focusCard(index + (e.key === "ArrowDown" ? 1 : -1));
      return;
    }
    if (!onCard) return;
    const card = bank.cardAt(index);
    if (!card) return;
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void bank.copy(card.id);
    } else if (e.key === "Enter") {
      e.preventDefault();
      bank.toggleExpanded(card.id);
    } else if (e.key === " ") {
      e.preventDefault();
      bank.toggleSelected(card.id);
    } else if (e.key === "Home") {
      e.preventDefault();
      void focusCard(0);
    } else if (e.key === "End") {
      e.preventDefault();
      void focusCard(bank.total - 1);
    }
  }

  /** Called by BankPane (e.g. after the search field): focus the current card. */
  export function focusCurrent(): void {
    void focusCard(bank.focusIndex);
  }
</script>

<!-- The list is a composite widget (roving focus between card articles); key handling is delegated here. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  bind:this={scrollEl}
  class="hm-scroll h-full overflow-y-auto overscroll-contain"
  role="list"
  aria-label={hu.bank.a11y.list}
  aria-describedby="bank-kbd-hint"
  onkeydown={onKeyDown}
>
  <span id="bank-kbd-hint" class="sr-only">{hu.bank.a11y.keyboardHint}</span>
  <div class="relative w-full" style:height="{$virtualizer.getTotalSize() + 16}px">
    {#each vitems as vi (vi.key)}
      {@const row = bank.rows ? bank.rows[vi.index] : undefined}
      <div
        role="listitem"
        data-index={vi.index}
        use:measure
        class="absolute top-0 left-0 w-full px-4 pb-3"
        style:transform="translateY({vi.start + 12}px)"
      >
        {#if row?.kind === "divider"}
          <div class="flex items-center gap-3 pt-3 pb-1">
            <span class="text-base font-bold text-ink">{hu.bank.exam.partDivider(row.part)}</span>
            <span class="h-px flex-1 bg-line-strong" aria-hidden="true"></span>
          </div>
        {:else}
          {@const index = row?.kind === "card" ? row.index : vi.index}
          {@const card = bank.items[index]}
          {#if card}
            <ProblemCardView {card} {index} {examPaper} />
          {:else}
            <CardSkeleton />
          {/if}
        {/if}
      </div>
    {/each}
  </div>
</div>

<style>
  .hm-scroll {
    scrollbar-gutter: stable;
  }
</style>
