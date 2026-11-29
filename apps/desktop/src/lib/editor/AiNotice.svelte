<!-- Calm inline notice for an AI failure (never a code): what happened + what to do, with a link to Settings when it helps. -->
<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import Settings from "@lucide/svelte/icons/settings";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { ai } from "./ai.svelte";
</script>

{#if ai.error}
  <div class="flex flex-wrap items-center gap-3 rounded-card border border-danger bg-danger-bg px-4 py-2.5 text-danger" role="alert">
    <CircleAlert size={18} aria-hidden="true" />
    <p class="flex-1 text-base">{ai.error.text}</p>
    {#if ai.error.settings}
      <Button variant="secondary" icon={Settings} label={hu.editor.actions.openAiSettings} onclick={() => ui.openSettings("ai")} />
    {/if}
    <Button variant="ghost" label={hu.actions.close} onclick={() => (ai.error = null)} />
  </div>
{/if}
