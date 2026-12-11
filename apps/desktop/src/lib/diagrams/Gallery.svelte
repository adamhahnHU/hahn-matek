<!--
  "Milyen ábrát készítesz?" — the Diagram Studio's start page (plan §1.5). Tiles grouped by topic, each with a
  sample picture drawn by the real renderer (generated `THUMBNAILS`), its Hungarian name and ready-made presets.
  Recently used kinds come first; the search filters kinds, groups and presets.
-->
<script lang="ts">
  import Search from "@lucide/svelte/icons/search";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { filterGallery, recentKinds, type GalleryMatch, type PresetId } from "./gallery";
  import type { DiagramKind } from "./model";
  import { THUMBNAILS } from "./mock/samples";
  import { fill } from "./num";

  interface Props {
    onPick: (kind: DiagramKind, preset?: PresetId) => void;
  }

  let { onPick }: Props = $props();
  const T = hu.diagrams;
  const uid = $props.id();

  let query = $state("");
  const groups = $derived(filterGallery(query));
  const recent = $derived.by(() => {
    if (query.trim()) return [];
    const all = groups.flatMap((g) => g.items);
    return recentKinds()
      .map((k) => all.find((m) => m.kind === k))
      .filter((m): m is GalleryMatch => !!m);
  });
</script>

<!-- The tile is a composite picker control (thumbnail + name), like the answer-space picker; its visible text is
     the accessible name, so it is not an icon-only button. -->
{#snippet tile(m: GalleryMatch)}
  <li class="flex min-w-0 flex-col rounded-card border border-line bg-paper">
    <button
      type="button"
      class="group flex flex-col gap-2 rounded-t-card p-3 text-left hover:bg-primary-subtle focus-visible:bg-primary-subtle"
      onclick={() => onPick(m.kind)}
    >
      <span class="thumb flex h-28 items-center justify-center overflow-hidden rounded-control bg-paper" aria-hidden="true">
        <!-- eslint-disable-next-line svelte/no-at-html-tags -- generated output of our own renderer (text escaped there) -->
        {@html THUMBNAILS[m.kind]}
      </span>
      <span class="text-body font-semibold text-ink group-hover:text-primary">{T.tabs[m.kind]}</span>
    </button>
    {#if m.presets.length > 0}
      <ul class="flex flex-col border-t border-line px-1 py-1" aria-label={fill(T.gallery.presetsOf, { kind: T.tabs[m.kind] })}>
        {#each m.presets as id (id)}
          <li>
            <Button variant="ghost" label={T.gallery.presets[id]} onclick={() => onPick(m.kind, id)} />
          </li>
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col overflow-y-auto bg-archive px-6 py-4">
  <div class="mx-auto flex w-full max-w-[1600px] flex-col gap-5">
    <div class="flex flex-wrap items-end gap-4">
      <h3 class="text-2xl font-bold text-ink">{T.gallery.heading}</h3>
      <div class="ml-auto flex w-full max-w-md flex-col gap-1">
        <label for="gallery-search-{uid}" class="text-base font-semibold text-ink">{T.gallery.search}</label>
        <div class="relative">
          <Search size={16} aria-hidden="true" class="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-ink-muted" />
          <input
            id="gallery-search-{uid}"
            type="search"
            bind:value={query}
            placeholder={T.gallery.searchPlaceholder}
            class="h-9 w-full rounded-control border border-line-strong bg-paper pr-2.5 pl-8 text-base text-ink hover:border-ink-muted"
          />
        </div>
      </div>
    </div>

    {#if recent.length > 0}
      <section aria-labelledby="gallery-recent-{uid}" class="flex flex-col gap-2">
        <h4 id="gallery-recent-{uid}" class="text-lg font-bold text-ink">{T.gallery.recent}</h4>
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-3">
          {#each recent as m (m.kind)}{@render tile(m)}{/each}
        </ul>
      </section>
    {/if}

    {#each groups as g (g.id)}
      <section aria-labelledby="gallery-{g.id}-{uid}" class="flex flex-col gap-2">
        <h4 id="gallery-{g.id}-{uid}" class="text-lg font-bold text-ink">{T.gallery.groups[g.id]}</h4>
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-3">
          {#each g.items as m (m.kind)}{@render tile(m)}{/each}
        </ul>
      </section>
    {:else}
      <p class="text-body text-ink-muted" role="status">{T.gallery.noResults}</p>
    {/each}
  </div>
</div>

<style>
  .thumb :global(svg) {
    display: block;
    max-width: 100%;
    max-height: 100%;
    width: auto;
    height: 100%;
  }
</style>
