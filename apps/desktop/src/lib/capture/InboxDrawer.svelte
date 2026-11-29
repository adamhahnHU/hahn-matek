<!--
  Beérkezett fotók drawer (left edge, next to the Feladatbank): virtualized list of photo jobs grouped by album,
  Hungarian status chips, desktop photo drop, and the side-by-side review (InboxReview).
-->
<script lang="ts">
  import ImagePlus from "@lucide/svelte/icons/image-plus";
  import Send from "@lucide/svelte/icons/send";
  import { createVirtualizer } from "@tanstack/svelte-virtual";
  import { untrack } from "svelte";
  import { get } from "svelte/store";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { editing } from "../editor/editing.svelte";
  import Modal from "../editor/ui/Modal.svelte";
  import { sheet } from "../state/sheet.svelte";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { flattenEntries } from "./inbox-logic";
  import { inbox } from "./inbox.svelte";
  import InboxReview from "./InboxReview.svelte";
  import JobRow from "./JobRow.svelte";

  const t = hu.inbox;
  let scrollEl: HTMLDivElement | null = $state(null);
  let fileInput: HTMLInputElement | undefined = $state();
  let dragging = $state(false);

  const rows = $derived(flattenEntries(inbox.groups));

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scrollEl,
    estimateSize: (i) => (rows[i]?.kind === "album" ? 40 : 108),
    overscan: 6,
  });
  const vitems = $derived($virtualizer.getVirtualItems());

  $effect(() => {
    const count = rows.length;
    untrack(() => get(virtualizer).setOptions({ count }));
  });

  $effect(() => {
    if (inbox.drawerOpen) {
      // One live editor at a time: finish a sheet block that is still open.
      if (sheet.editing) {
        editing.commit();
        sheet.stopEditing();
      }
      void inbox.refresh();
    }
  });

  const measure = (node: HTMLDivElement) => get(virtualizer).measureElement(node);

  const hasFiles = (e: DragEvent): boolean => !!e.dataTransfer?.types.includes("Files");

  function onDragOver(e: DragEvent): void {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragging = true;
  }

  function onDrop(e: DragEvent): void {
    dragging = false;
    if (!hasFiles(e)) return;
    e.preventDefault();
    void inbox.drop([...(e.dataTransfer?.files ?? [])]);
  }
</script>

<Modal open={inbox.drawerOpen} kind="drawer" side="left" width="1180px" title={t.title} description={t.description} onclose={() => inbox.closeDrawer()}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="relative h-full min-h-[60vh]"
    ondragover={onDragOver}
    ondragleave={(e) => {
      if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) dragging = false;
    }}
    ondrop={onDrop}
  >
    {#if inbox.review}
      {#key inbox.review.job_id}<InboxReview job={inbox.review} />{/key}
    {:else}
      <div class="flex h-full min-h-0 flex-col">
        <div class="flex shrink-0 flex-wrap items-center gap-3 border-b border-line px-5 py-2.5">
          <Button variant="secondary" icon={ImagePlus} label={t.dropBrowse} onclick={() => fileInput?.click()} />
          <input
            bind:this={fileInput}
            type="file"
            accept="image/*"
            multiple
            class="sr-only"
            tabindex="-1"
            aria-hidden="true"
            onchange={(e) => {
              void inbox.drop([...(e.currentTarget.files ?? [])]);
              e.currentTarget.value = "";
            }}
          />
          <span class="ml-auto"></span>
          <Checkbox checked={inbox.includeDone} label={t.showDone} onchange={(v) => void inbox.setIncludeDone(v)} />
        </div>

        {#if !inbox.loaded}
          <p class="px-5 py-6 text-base text-ink-muted" role="status">{t.loading}</p>
        {:else if rows.length === 0}
          <div class="flex max-w-xl flex-col items-start gap-3 px-5 py-8">
            <p class="text-body text-ink">{t.empty}</p>
            <Button
              variant="secondary"
              icon={Send}
              label={t.connectPhone}
              onclick={() => {
                inbox.closeDrawer();
                ui.openSettings("telegram");
              }}
            />
          </div>
        {:else}
          <div bind:this={scrollEl} class="min-h-0 flex-1 overflow-y-auto" role="list" aria-label={t.list}>
            <div class="relative w-full" style:height="{$virtualizer.getTotalSize() + 12}px">
              {#each vitems as vi (vi.key)}
                {@const row = rows[vi.index]}
                {#if row}
                  <div role="listitem" data-index={vi.index} use:measure class="absolute top-0 left-0 w-full px-5 pb-2" style:transform="translateY({vi.start + 8}px)">
                    {#if row.kind === "album"}
                      <p class="flex items-center gap-3 pt-2 text-base font-bold text-ink">
                        {t.album(row.count)}<span class="h-px flex-1 bg-line-strong" aria-hidden="true"></span>
                      </p>
                    {:else}
                      <JobRow job={row.job} inAlbum={row.inAlbum} />
                    {/if}
                  </div>
                {/if}
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}

    {#if dragging}
      <div class="pointer-events-none absolute inset-2 z-10 flex items-center justify-center rounded-card border-2 border-dashed border-primary bg-primary-subtle">
        <p class="text-lg font-semibold text-primary">{t.dropHint}</p>
      </div>
    {/if}
  </div>
</Modal>
