<!--
  Strip above the paper of a version (only while the sheet has ≥ 2 versions): where it came from, optional extra
  controls (parity badge, regeneration) and the labelled "Változat törlése" with an in-place confirmation.
-->
<script lang="ts">
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import type { Snippet } from "svelte";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { sourceIndex } from "./sheet-logic";

  interface Props {
    group: number;
    children?: Snippet;
  }

  let { group, children }: Props = $props();

  const v = hu.editor.versions;
  let confirming = $state(false);

  const label = $derived(sheet.label(group) ?? "");
  const from = $derived(sourceIndex(sheet.groups, group));
  const generated = $derived(sheet.isGenerated(group));

  // Switching to another version closes the question.
  $effect(() => {
    void group;
    confirming = false;
  });

  function remove(): void {
    const name = label;
    if (sheet.removeVersion(group)) ui.toast("info", v.deleted(name));
    confirming = false;
  }
</script>

{#if sheet.groups.length > 1}
  <div class="flex flex-wrap items-center gap-3">
    {#if generated}
      <span class="text-base text-ink-muted">{v.generatedFrom(sheet.label(from))}</span>
    {/if}
    {@render children?.()}
    <span class="ml-auto flex flex-wrap items-center gap-2">
      {#if confirming}
        <span class="text-base text-danger" role="alert">{v.confirmDelete(label)}</span>
        <Button variant="danger" icon={Trash2} label={v.confirmDeleteYes} onclick={remove} />
        <Button variant="ghost" label={hu.actions.cancel} onclick={() => (confirming = false)} />
      {:else}
        <Button variant="ghost" icon={Trash2} label={v.delete} title={v.deleteTitle} onclick={() => (confirming = true)} />
      {/if}
    </span>
  </div>
{/if}
