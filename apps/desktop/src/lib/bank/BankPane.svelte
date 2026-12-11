<!--
  Feladatbank — the Total Commander left pane on the archive surface (SPEC §5.2, Addendum A).
  Header · scope switcher + search · (Érettségi bar) · filters · toolbar · virtualized cards · batch footer.
-->
<script lang="ts">
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import ChevronsRight from "@lucide/svelte/icons/chevrons-right";
  import Eraser from "@lucide/svelte/icons/eraser";
  import FolderTree from "@lucide/svelte/icons/folder-tree";
  import FunnelX from "@lucide/svelte/icons/funnel-x";
  import Maximize2 from "@lucide/svelte/icons/maximize-2";
  import Minimize2 from "@lucide/svelte/icons/minimize-2";
  import Plus from "@lucide/svelte/icons/plus";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Search from "@lucide/svelte/icons/search";
  import SlidersHorizontal from "@lucide/svelte/icons/sliders-horizontal";
  import Upload from "@lucide/svelte/icons/upload";
  import X from "@lucide/svelte/icons/x";
  import { onMount } from "svelte";
  import { slide } from "svelte/transition";

  import type { Scope } from "../bindings/Scope";
  import CopyCheck from "@lucide/svelte/icons/copy-check";
  import Button from "../components/Button.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import CardSkeleton from "./CardSkeleton.svelte";
  import ErettsegiBar from "./ErettsegiBar.svelte";
  import FilterPanel from "./FilterPanel.svelte";
  import { clearAll, clearFilter, paperTitle, withScope } from "./filters";
  import ProblemList from "./ProblemList.svelte";
  import TopicTreeFilter from "./TopicTreeFilter.svelte";
  import { bank } from "./store.svelte";

  const b = hu.bank;
  let root: HTMLDivElement | undefined = $state();
  let searchInput: HTMLInputElement | undefined = $state();
  let list: ProblemList | undefined = $state();
  let paneWidth = $state(0);
  let viewportHeight = $state(typeof window === "undefined" ? 1000 : window.innerHeight);

  const scopeOptions: { value: Scope; label: string }[] = [
    { value: "all", label: b.scope.all },
    { value: "library", label: b.scope.library },
    { value: "erettsegi", label: b.scope.erettsegi },
  ];

  const f = $derived(bank.filters);
  const wide = $derived(paneWidth >= 900);
  const filtersOpen = $derived(bank.filtersOpen ?? (wide && viewportHeight >= 800));
  const full = $derived(ui.paneMode === "bank");
  const hiddenActive = $derived(bank.active.filter((a) => a.key !== "text").length);
  const paper = $derived.by(() => {
    if (bank.ordering !== "exam_paper") return null;
    if (f.sourceId) return bank.sources.find((s) => s.id === f.sourceId) ?? null;
    return (
      bank.sources.find(
        (s) => s.kind === "erettsegi" && s.exam_year === f.examYear && s.exam_session === f.examSession && s.exam_level === f.examLevel,
      ) ?? null
    );
  });

  onMount(() => {
    bank.init();
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      const editable = !!t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || !!t.closest("math-field"));
      const inBank = !!t && !!root?.contains(t);
      const onBody = !t || t === document.body;
      if (e.key === "/" && !editable && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        searchInput?.focus();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f" && (inBank || onBody)) {
        e.preventDefault();
        searchInput?.focus();
        searchInput?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === "Escape" && f.text) {
      e.preventDefault();
      bank.setFilters({ ...f, text: "" });
    } else if (e.key === "ArrowDown" || (e.key === "Enter" && bank.total > 0)) {
      e.preventDefault();
      list?.focusCurrent();
    }
  }

  function clearSearch() {
    bank.setFilters({ ...f, text: "" });
    searchInput?.focus();
  }
</script>

<svelte:window bind:innerHeight={viewportHeight} />

<div bind:this={root} bind:clientWidth={paneWidth} class="flex h-full min-h-0 flex-col bg-archive">
  <!-- Header -->
  <div class="flex h-12 shrink-0 items-center gap-3 border-b border-line px-4">
    <h2 class="text-base font-bold tracking-caps text-ink">{b.headingCaps}</h2>
    <span class="text-base text-ink-muted tabular-nums" aria-live="polite">
      {bank.phase === "loading" ? b.countLoading : b.count(bank.total)}
    </span>
    <div class="ml-auto">
      <Button
        variant="ghost"
        icon={full ? Minimize2 : Maximize2}
        label={full ? b.backToSplit : b.fullView}
        title={full ? undefined : b.fullViewTitle}
        onclick={() => ui.togglePane("bank")}
      />
    </div>
  </div>

  <!-- Scope + search + filters -->
  <div class="flex shrink-0 flex-col gap-3 border-b border-line px-4 pt-3 pb-3">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-2.5">
      <SegmentedControl
        options={scopeOptions}
        value={f.scope}
        label={b.scope.label}
        fill={!wide}
        onchange={(scope) => bank.setFilters(withScope(f, scope, bank.sources))}
      />
      <div class="relative min-w-[16rem] flex-1">
        <Search size={17} aria-hidden="true" class="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-ink-muted" />
        <input
          bind:this={searchInput}
          type="search"
          value={f.text}
          placeholder={b.search.placeholder}
          aria-label={b.search.label}
          title={b.search.shortcutTitle}
          autocomplete="off"
          spellcheck="false"
          class="h-9 w-full rounded-control border border-line-strong bg-paper pr-28 pl-9 text-base text-ink placeholder:text-ink-muted hover:border-ink-muted [&::-webkit-search-cancel-button]:appearance-none"
          oninput={(e) => bank.setFilters({ ...f, text: e.currentTarget.value }, true)}
          onkeydown={onSearchKey}
        />
        {#if f.text}
          <div class="absolute top-1/2 right-0.5 -translate-y-1/2">
            <Button variant="ghost" icon={X} label={b.search.clear} title={b.search.clearTitle} onclick={clearSearch} />
          </div>
        {/if}
      </div>
    </div>

    {#if f.scope === "erettsegi"}
      <ErettsegiBar />
    {/if}

    {#if filtersOpen}
      <div transition:slide={{ duration: 120 }}>
        <FilterPanel />
      </div>
    {/if}
  </div>

  <!-- Toolbar: filter toggle, active filters, new / import -->
  <div class="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1.5 px-4 pt-2.5 pb-1">
    <Button
      variant="ghost"
      icon={filtersOpen ? ChevronUp : SlidersHorizontal}
      label={filtersOpen ? hu.bank.filters.region : hiddenActive ? `${hu.bank.filters.region} (${hiddenActive})` : hu.bank.filters.region}
      aria-expanded={filtersOpen}
      onclick={() => (bank.filtersOpen = !filtersOpen)}
    />
    <Button
      variant="ghost"
      icon={bank.topicsOpen ? ChevronUp : FolderTree}
      label={hu.topics.filter.toggleOpen}
      aria-expanded={bank.topicsOpen}
      onclick={() => (bank.topicsOpen = !bank.topicsOpen)}
    />
    {#if bank.active.length}
      <span class="ml-1 text-sm text-ink-muted">{b.filters.summary}</span>
      {#each bank.active as a (a.key)}
        <button
          type="button"
          class="inline-flex h-7 max-w-64 items-center gap-1 rounded-control border border-primary bg-primary-subtle pr-1.5 pl-2 text-sm font-semibold text-primary hover:bg-paper"
          title={b.filters.removeOne(a.label)}
          aria-label={b.filters.removeOne(a.label)}
          onclick={() => bank.setFilters(clearFilter(f, a.key))}
        >
          <span class="truncate">{a.label}</span><X size={14} aria-hidden="true" />
        </button>
      {/each}
      <Button variant="ghost" icon={FunnelX} label={b.filters.clear} onclick={() => bank.setFilters(clearAll(f))} />
    {/if}
    <div class="ml-auto flex items-center gap-2">
      <Button variant="secondary" icon={Plus} label={b.actions.newProblem} onclick={() => ui.toast("info", b.actions.newProblemSoon)} />
      <Button variant="secondary" icon={CopyCheck} label={hu.dedup.open} title={hu.dedup.openTitle} onclick={() => (ui.dedupOpen = true)} />
      <Button variant="secondary" icon={Upload} label={b.actions.import} onclick={() => (ui.importOpen = true)} />
    </div>
  </div>

  {#if bank.topicsOpen}
    <div class="shrink-0 px-4 pt-1.5 pb-1" transition:slide={{ duration: 120 }}>
      <TopicTreeFilter />
    </div>
  {/if}

  {#if paper}
    <div class="shrink-0 px-4 pt-1.5 pb-0.5">
      <p class="text-lg font-bold text-ink">{paperTitle(paper)}</p>
      <p class="text-sm text-ink-muted">{b.exam.paperNote}</p>
    </div>
  {/if}

  <!-- Results -->
  <div class="relative min-h-0 flex-1">
    {#if bank.phase === "loading"}
      <div class="flex flex-col gap-3 px-4 pt-3" aria-busy="true">
        {#each [0, 1, 2, 3] as i (i)}<CardSkeleton />{/each}
      </div>
    {:else if bank.phase === "error"}
      <div class="mx-4 mt-4 flex flex-col items-start gap-3 rounded-card border border-line bg-paper p-4" role="alert">
        <p class="text-base text-ink">{errorText(bank.error)}</p>
        <Button variant="secondary" icon={RotateCcw} label={b.states.errorRetry} onclick={() => bank.refresh()} />
      </div>
    {:else if bank.bankEmpty}
      <div class="mx-4 mt-6 flex max-w-xl flex-col items-start gap-3">
        <p class="text-body text-ink">{b.states.emptyBank}</p>
        <Button variant="primary" icon={Upload} label={b.actions.import} onclick={() => (ui.importOpen = true)} />
      </div>
    {:else if bank.total === 0}
      <div class="mx-4 mt-6 flex max-w-xl flex-col items-start gap-2">
        <p class="text-body font-semibold text-ink">{b.states.noResults}</p>
        <p class="text-base text-ink-muted">{b.states.noResultsHint}</p>
        <div class="mt-1"><Button variant="secondary" icon={Eraser} label={b.filters.clear} onclick={() => bank.setFilters(clearAll(f))} /></div>
      </div>
    {:else}
      <ProblemList bind:this={list} />
    {/if}
  </div>

  <!-- Batch transfer -->
  {#if bank.selected.size > 0}
    <div class="flex shrink-0 flex-wrap items-center gap-3 border-t border-line bg-paper px-4 py-2.5" transition:slide={{ duration: 120 }}>
      <Button
        variant="primary"
        icon={ChevronsRight}
        label={bank.batchCopying ? b.batch.copying : b.batch.copy(bank.selected.size)}
        disabled={bank.batchCopying}
        onclick={() => bank.copySelected()}
      />
      <Button variant="ghost" icon={X} label={b.batch.clear} onclick={() => bank.selected.clear()} />
      <span class="ml-auto text-sm text-ink-muted">{b.batch.selected(bank.selected.size)}</span>
    </div>
  {/if}
</div>
