<script lang="ts">
  import { onMount } from "svelte";

  import { type AppStatus, getAppStatus } from "./lib/api";
  import SplitPane from "./lib/components/SplitPane.svelte";
  import { hu } from "./lib/i18n/hu";

  let status: AppStatus | null = $state(null);
  let loadFailed = $state(false);

  onMount(async () => {
    try {
      status = await getAppStatus();
    } catch (err) {
      console.error(err);
      loadFailed = true;
    }
  });
</script>

<div class="flex h-full flex-col">
  <header class="flex h-11 shrink-0 items-center gap-4 border-b border-line bg-paper px-4">
    <span class="text-lg font-bold text-ink">{hu.app.title}</span>
    <span class="text-ink-muted">{hu.app.untitledSheet}</span>
    <span class="ml-auto text-sm text-ink-muted">{hu.status.offlineReady}</span>
  </header>

  {#if loadFailed}
    <div role="alert" class="border-b border-danger bg-danger-bg px-4 py-2 text-danger">{hu.status.loadError}</div>
  {/if}

  <main class="min-h-0 flex-1">
    <SplitPane>
      {#snippet left()}
        <div class="flex h-full flex-col">
          <div class="flex items-center justify-between border-b border-line px-4 py-3">
            <h2 class="text-sm font-semibold tracking-caps text-ink-muted uppercase">{hu.bank.heading}</h2>
            {#if status}
              <span class="text-sm text-ink-muted">{hu.bank.count(status.counts.problems)}</span>
            {/if}
          </div>
          <div class="m-4 rounded-card border border-line bg-paper p-6">
            <p class="text-lg font-semibold">{hu.bank.emptyTitle}</p>
            <p class="mt-1 text-body text-ink-muted">{hu.bank.emptyBody}</p>
          </div>
        </div>
      {/snippet}

      {#snippet right()}
        <div class="flex h-full flex-col">
          <div class="flex items-center border-b border-line bg-archive px-4 py-3">
            <h2 class="text-sm font-semibold tracking-caps text-ink-muted uppercase">{hu.editor.heading}</h2>
          </div>
          <div class="min-h-0 flex-1 overflow-auto p-6">
            <article
              class="mx-auto aspect-[210/297] w-full max-w-[794px] bg-paper p-[76px] font-paper shadow-paper"
              aria-label={hu.app.untitledSheet}
            >
              <p class="text-xl font-bold">{hu.editor.emptyTitle}</p>
              <p class="mt-2 text-body text-ink-muted">{hu.editor.emptyBody}</p>
            </article>
          </div>
        </div>
      {/snippet}
    </SplitPane>
  </main>
</div>
