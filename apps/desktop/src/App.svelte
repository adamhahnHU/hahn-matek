<!--
  Window shell (owner: shell): slim top bar + Total Commander dual pane + global dialogs.
  Feature areas live in lib/bank (left), lib/editor (right), lib/diagrams (studio), lib/settings.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Inbox from "@lucide/svelte/icons/inbox";
  import Send from "@lucide/svelte/icons/send";
  import Settings from "@lucide/svelte/icons/settings";
  import WifiOff from "@lucide/svelte/icons/wifi-off";

  import { api } from "./lib/api/commands";
  import { initTransport, type TransportKind } from "./lib/api/transport";
  import BankPane from "./lib/bank/BankPane.svelte";
  import type { AppStatus } from "./lib/bindings/AppStatus";
  import Button from "./lib/components/Button.svelte";
  import SplitPane from "./lib/components/SplitPane.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import DiagramStudio from "./lib/diagrams/DiagramStudio.svelte";
  import EditorPane from "./lib/editor/EditorPane.svelte";
  import WorksheetsDrawer from "./lib/editor/WorksheetsDrawer.svelte";
  import { hu } from "./lib/i18n/hu";
  import SettingsDialog from "./lib/settings/SettingsDialog.svelte";
  import { ui } from "./lib/state/ui.svelte";

  let status: AppStatus | null = $state(null);
  let transport: TransportKind | null = $state(null);
  let loadFailed = $state(false);

  onMount(() => {
    ui.online = navigator.onLine;
    const on = () => (ui.online = true);
    const off = () => (ui.online = false);
    window.addEventListener("online", on);
    window.addEventListener("offline", off);

    void (async () => {
      try {
        transport = await initTransport();
        status = await api.appStatus();
        if (status.seeded_now) ui.toast("ok", hu.status.welcomeSeeded, 6000);
      } catch (err) {
        console.error(err);
        loadFailed = true;
      }
    })();

    return () => {
      window.removeEventListener("online", on);
      window.removeEventListener("offline", off);
    };
  });
</script>

<div class="flex h-full flex-col">
  <header class="flex h-12 shrink-0 items-center gap-2 border-b border-line bg-paper px-4">
    <span class="mr-2 text-lg font-bold text-ink">{hu.app.title}</span>
    <div class="ml-auto flex items-center gap-1">
      {#if !ui.online}
        <span class="mr-2 inline-flex items-center gap-1.5 text-sm text-warn-ink" role="status">
          <WifiOff size={15} aria-hidden="true" />{hu.status.offline}
        </span>
      {/if}
      <Button variant="ghost" icon={FolderOpen} label={hu.topBar.previousTests} onclick={() => (ui.worksheetsDrawerOpen = true)} />
      <Button variant="ghost" icon={Inbox} label={hu.topBar.inbox} title={hu.topBar.inboxSoon} onclick={() => ui.toast("info", hu.topBar.inboxSoon)} />
      <Button variant="ghost" icon={Send} label={hu.topBar.telegram} title={hu.topBar.inboxSoon} onclick={() => ui.toast("info", hu.topBar.inboxSoon)} />
      <Button variant="ghost" icon={Settings} label={hu.topBar.settings} onclick={() => ui.openSettings()} />
    </div>
  </header>

  {#if loadFailed}
    <div role="alert" class="border-b border-danger bg-danger-bg px-4 py-2 text-danger">{hu.status.loadError}</div>
  {:else if transport === "mock"}
    <div role="status" class="border-b border-warn-line bg-warn-bg px-4 py-1.5 text-sm text-warn-ink">{hu.status.demoMode}</div>
  {/if}

  <main class="min-h-0 flex-1">
    {#if ui.paneMode === "split"}
      <SplitPane bind:ratio={ui.splitRatio}>
        {#snippet left()}<BankPane />{/snippet}
        {#snippet right()}<EditorPane />{/snippet}
      </SplitPane>
    {:else if ui.paneMode === "bank"}
      <section class="h-full bg-archive"><BankPane /></section>
    {:else}
      <section class="h-full bg-desk"><EditorPane /></section>
    {/if}
  </main>
</div>

<SettingsDialog />
<WorksheetsDrawer />
<DiagramStudio />
<Toasts />
