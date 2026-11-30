<!-- Non-blocking notices, bottom-right of the right pane, above the action bar, so the sheet controls and the tabs stay clear. Owner: shell. -->
<script lang="ts">
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";

  const tone = {
    info: "border-line-strong bg-paper text-ink",
    ok: "border-ok bg-ok-bg text-ok",
    warn: "border-warn-line bg-warn-bg text-warn-ink",
    error: "border-danger bg-danger-bg text-danger",
  } as const;
</script>

<div class="pointer-events-none fixed right-4 bottom-[var(--hm-toast-bottom,1rem)] z-50 flex w-[420px] max-w-[calc(100vw-2rem)] flex-col gap-2" aria-live="polite">
  {#each ui.toasts as t (t.id)}
    <div class="pointer-events-auto flex items-start gap-3 rounded-card border px-4 py-3 shadow-paper {tone[t.kind]}" role={t.kind === "error" ? "alert" : "status"}>
      <p class="flex-1 text-base">{t.text}</p>
      <button type="button" class="text-sm underline" onclick={() => ui.dismissToast(t.id)}>{hu.actions.close}</button>
    </div>
  {/each}
</div>
