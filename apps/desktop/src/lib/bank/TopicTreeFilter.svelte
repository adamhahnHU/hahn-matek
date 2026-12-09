<!--
  Témakörök — collapsible tree filter in the Feladatbank (ADR-025 §4). Counts are those of the current search, scope and
  filters; selecting a node shows its whole subtree. Keyboard: arrows, Home/End, Enter/Space (select), Right/Left (expand/collapse).
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FunnelX from "@lucide/svelte/icons/funnel-x";
  import Settings from "@lucide/svelte/icons/settings";
  import { tick } from "svelte";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { buildTree, expandPathTo, flattenRows, treeKey, visibleTree } from "../topics/tree";
  import { clearFilter } from "./filters";
  import { bank } from "./store.svelte";

  const t = hu.topics.filter;
  const selected = $derived(bank.filters.topicId);
  const rows = $derived(
    flattenRows(visibleTree(buildTree(bank.topics), { showEmpty: bank.showEmptyTopics, selectedId: selected }), bank.topicsExpanded),
  );
  let focusId: number | null = $state(null);
  let treeEl: HTMLDivElement | undefined = $state();

  // Roving tabindex: the selected row, else the focused one, else the first.
  const tabId = $derived(
    [focusId, selected].find((id) => id != null && rows.some((r) => r.item.node.id === id)) ?? rows[0]?.item.node.id ?? null,
  );

  // Show the selected node even inside collapsed branches.
  $effect(() => {
    if (selected != null && bank.topics.length) for (const id of expandPathTo(bank.topics, selected)) bank.topicsExpanded.add(id);
  });

  function select(id: number) {
    const f = bank.filters;
    bank.setFilters(f.topicId === id ? clearFilter(f, "topicId") : { ...f, topicId: id });
  }

  function toggle(id: number) {
    if (bank.topicsExpanded.has(id)) bank.topicsExpanded.delete(id);
    else bank.topicsExpanded.add(id);
  }

  async function focusRow(id: number) {
    focusId = id;
    await tick();
    treeEl?.querySelector<HTMLElement>(`[data-topic="${id}"]`)?.focus();
  }

  function onKey(e: KeyboardEvent, id: number) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const r = treeKey(rows, bank.topicsExpanded, id, e.key);
    if (!r) return;
    e.preventDefault();
    if (r.kind === "focus") void focusRow(r.id);
    else if (r.kind === "expand" || r.kind === "collapse") toggle(r.id);
    else select(r.id);
  }
</script>

<section class="rounded-card border border-line bg-paper" aria-label={t.heading}>
  <div class="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-line px-3 py-1.5">
    <h3 class="text-sm font-bold tracking-caps text-ink-muted uppercase">{t.heading}</h3>
    <Checkbox label={t.showEmpty} checked={bank.showEmptyTopics} onchange={(v) => (bank.showEmptyTopics = v)} />
    <div class="ml-auto flex items-center gap-1">
      {#if selected != null}
        <Button variant="ghost" icon={FunnelX} label={t.clear} onclick={() => bank.setFilters(clearFilter(bank.filters, "topicId"))} />
      {/if}
      <Button variant="ghost" icon={Settings} label={t.manage} title={t.manageTitle} onclick={() => ui.openSettings("topics")} />
    </div>
  </div>

  <div bind:this={treeEl} class="max-h-48 overflow-y-auto py-1" role="tree" aria-label={t.treeLabel}>
    {#if !bank.topicsLoaded}
      <p class="px-3 py-2 text-base text-ink-muted">{t.loading}</p>
    {:else if rows.length === 0}
      <p class="px-3 py-2 text-base text-ink-muted">{bank.topics.length ? t.noneVisible : t.empty}</p>
    {/if}
    {#each rows as row (row.item.node.id)}
      {@const n = row.item.node}
      {@const kids = row.item.children.length > 0}
      {@const open = bank.topicsExpanded.has(n.id)}
      <div
        role="treeitem"
        data-topic={n.id}
        tabindex={tabId === n.id ? 0 : -1}
        aria-level={row.item.depth}
        aria-posinset={row.pos}
        aria-setsize={row.size}
        aria-selected={selected === n.id}
        aria-expanded={kids ? open : undefined}
        class="flex min-h-8 cursor-pointer items-center gap-1 pr-3 text-base transition-colors {selected === n.id
          ? 'bg-primary-subtle font-semibold text-primary'
          : 'text-ink hover:bg-archive'} {n.total_count === 0 && selected !== n.id ? 'text-ink-muted' : ''}"
        style:padding-left="{0.5 + (row.item.depth - 1) * 1.1}rem"
        onclick={() => select(n.id)}
        onfocus={() => (focusId = n.id)}
        onkeydown={(e) => onKey(e, n.id)}
      >
        {#if kids}
          <button
            type="button"
            tabindex="-1"
            class="inline-flex size-6 shrink-0 items-center justify-center rounded-control text-ink-muted hover:bg-desk"
            aria-label={open ? t.collapse(n.name) : t.expand(n.name)}
            onclick={(e) => {
              e.stopPropagation();
              toggle(n.id);
            }}
          >
            {#if open}<ChevronDown size={16} aria-hidden="true" />{:else}<ChevronRight size={16} aria-hidden="true" />{/if}
          </button>
        {:else}
          <span class="size-6 shrink-0" aria-hidden="true"></span>
        {/if}
        <span class="min-w-0 flex-1 truncate" title={n.name}>{n.name}</span>
        <span class="shrink-0 text-sm tabular-nums {selected === n.id ? 'text-primary' : 'text-ink-muted'}" aria-label={t.count(n.total_count)}>{n.total_count}</span>
      </div>
    {/each}
  </div>
</section>
