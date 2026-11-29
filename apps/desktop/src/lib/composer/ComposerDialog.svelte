<!--
  „Összeállítás kérés alapján”: one focused modal (no chat): a plain-Hungarian request, four preset toggles and one
  primary button. The result fills the sheet; every auto-picked card then offers „Másik hasonlót” (see ProblemBlock).
-->
<script lang="ts">
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Settings from "@lucide/svelte/icons/settings";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import { onMount } from "svelte";

  import Button from "../components/Button.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import ToggleChip from "../components/ToggleChip.svelte";
  import Modal from "../editor/ui/Modal.svelte";
  import { ai } from "../editor/ai.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { buildRequest, PRESETS, togglePreset } from "./composer-logic";
  import { composer, type Placement } from "./composer.svelte";
  import type { ComposerPreset } from "../bindings/ComposerPreset";

  const c = hu.composer;
  let text = $state("");
  let preset: ComposerPreset | null = $state(null);
  let placement: Placement = $state("new");
  let hintIndex = $state(0);
  let field: HTMLTextAreaElement | undefined = $state();

  const hasTasks = $derived(sheet.ws.doc.group_a.length > 0);
  const blocked = $derived(ai.unavailable);
  const request = $derived(buildRequest(text, preset, c.presetFill));

  onMount(() => {
    const t = setInterval(() => (hintIndex = (hintIndex + 1) % c.placeholders.length), 4500);
    return () => clearInterval(t);
  });

  $effect(() => {
    if (composer.open) {
      void ai.refreshStatus();
      queueMicrotask(() => field?.focus());
    }
  });

  async function submit(): Promise<void> {
    if (composer.busy || blocked) return;
    if (!request) {
      composer.error = { code: "empty", text: c.empty };
      return;
    }
    await composer.compose(request, hasTasks ? placement : "new");
  }

  function onKey(e: KeyboardEvent): void {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void submit();
    }
  }
</script>

<Modal open={composer.open} title={c.title} description={c.description} width="640px" onclose={() => composer.close()}>
  <div class="flex flex-col gap-4 px-5 py-4">
    <div class="flex flex-col gap-1.5">
      <label for="hm-composer-text" class="text-base font-semibold text-ink">{c.requestLabel}</label>
      <textarea
        id="hm-composer-text"
        bind:this={field}
        bind:value={text}
        rows="5"
        placeholder={c.placeholders[hintIndex]}
        class="w-full resize-y rounded-control border border-line-strong bg-paper px-3 py-2 text-body text-ink placeholder:text-ink-muted hover:border-ink-muted"
        onkeydown={onKey}
      ></textarea>
      <p class="text-sm text-ink-muted">{c.shortcutHint}</p>
    </div>

    <div class="flex flex-col gap-1.5">
      <span id="hm-composer-presets" class="text-base font-semibold text-ink">{c.presetsLabel}</span>
      <div class="flex flex-wrap gap-2" role="group" aria-labelledby="hm-composer-presets">
        {#each PRESETS as p (p)}
          <ToggleChip label={c.presets[p]} pressed={preset === p} onclick={() => (preset = togglePreset(preset, p))} />
        {/each}
      </div>
    </div>

    {#if hasTasks}
      <div class="flex flex-col gap-1.5">
        <span class="text-base font-semibold text-ink">{c.placementLabel}</span>
        <p class="text-sm text-ink-muted">{c.placementNote}</p>
        <SegmentedControl
          label={c.placementLabel}
          value={placement}
          options={[
            { value: "new", label: c.placementNew },
            { value: "append", label: c.placementAppend },
          ]}
          onchange={(v) => (placement = v)}
        />
      </div>
    {/if}

    {#if composer.error}
      <p class="rounded-control border border-line-strong bg-archive px-3 py-2 text-base text-ink" role="alert">{composer.error.text}</p>
    {/if}
    {#if blocked}
      <div class="flex flex-wrap items-center gap-3 rounded-control border border-warn-line bg-warn-bg px-3 py-2 text-base text-warn-ink" role="status">
        <span class="flex-1">{ui.online ? c.needKey : c.offline}</span>
        {#if ui.online && !ai.configured}
          <Button
            variant="secondary"
            icon={Settings}
            label={c.openSettings}
            onclick={() => {
              composer.close();
              ui.openSettings("ai");
            }}
          />
        {/if}
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="ghost" label={hu.actions.cancel} onclick={() => composer.close()} />
    <Button
      variant="primary"
      icon={composer.busy ? LoaderCircle : Sparkles}
      label={composer.busy ? c.submitting : c.submit}
      disabled={composer.busy || !!blocked}
      onclick={() => void submit()}
    />
  {/snippet}
</Modal>
