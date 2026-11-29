<!-- Névjegy: version, where the data lives (phrased for a teacher, no paths), offline note. -->
<script lang="ts">
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import WifiOff from "@lucide/svelte/icons/wifi-off";
  import { onMount } from "svelte";

  import { api } from "../api/commands";
  import type { AppStatus } from "../bindings/AppStatus";
  import { hu } from "../i18n/hu";

  const a = hu.settings.about;
  let status: AppStatus | null = $state(null);

  onMount(() => {
    api.appStatus().then((s) => (status = s), () => (status = null));
  });
</script>

<section class="max-w-3xl px-8 py-6">
  <h3 class="text-2xl font-bold text-ink">{a.title}</h3>
  <p class="mt-3 text-lg font-semibold text-ink">{a.version(status?.version ?? "0.1.0")}</p>
  <p class="mt-1 text-base text-ink-muted">{a.tagline}</p>

  <div class="mt-6 flex gap-3 border-t border-line pt-5">
    <HardDrive size={20} class="mt-0.5 shrink-0 text-ink-muted" aria-hidden="true" />
    <div>
      <h4 class="text-base font-bold text-ink">{a.dataTitle}</h4>
      <p class="mt-1 text-base text-ink">{a.data}</p>
      {#if status}<p class="mt-1 text-base text-ink-muted">{a.counts(status.counts.problems)}</p>{/if}
    </div>
  </div>

  <div class="mt-5 flex gap-3 border-t border-line pt-5">
    <WifiOff size={20} class="mt-0.5 shrink-0 text-ink-muted" aria-hidden="true" />
    <div>
      <h4 class="text-base font-bold text-ink">{a.offlineTitle}</h4>
      <p class="mt-1 text-base text-ink">{a.offline}</p>
    </div>
  </div>
</section>
