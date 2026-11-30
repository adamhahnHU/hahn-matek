<!--
  `[ + Új változat ]` at the end of the tab row: a small menu with "Üres változat" (the teacher fills it) and
  "Generálás a(z) … változatból (AI)" (verifier-backed generator, runs with progress).
-->
<script lang="ts">
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";

  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { ai } from "./ai.svelte";
  import { editing } from "./editing.svelte";

  const t = hu.editor.tabs;
  let open = $state(false);
  let root: HTMLSpanElement | undefined = $state();

  const source = $derived(sheet.activeIndex);
  const sourceLabel = $derived(sheet.label(source));
  const generateText = $derived(sourceLabel ? t.generateFrom(sourceLabel) : t.generateFromSheet);
  const blocked = $derived(ai.unavailable ?? (sheet.items(source).length === 0 ? t.generateNeedsTasks : null));

  function addEmpty(): void {
    open = false;
    editing.commit();
    sheet.stopEditing();
    sheet.addEmptyVersion();
    ui.toast("ok", hu.editor.versions.added);
  }

  function generate(): void {
    open = false;
    editing.commit();
    sheet.stopEditing();
    void ai.generateVersion(source);
  }

  function onWindowPointer(e: PointerEvent): void {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={onWindowPointer} />

<span bind:this={root} class="relative mb-1 ml-2 inline-flex self-center" role="presentation" onkeydown={(e) => e.key === "Escape" && (open = false)}>
  <button
    type="button"
    class="inline-flex h-8 items-center gap-2 rounded-control border border-line-strong bg-paper px-3 text-base whitespace-nowrap text-ink transition-colors hover:bg-archive active:bg-desk disabled:opacity-50"
    aria-haspopup="menu"
    aria-expanded={open}
    title={t.newVersionTitle}
    disabled={ai.versionBusy}
    onclick={() => (open = !open)}
  >
    {#if ai.versionBusy}<LoaderCircle size={16} class="hm-spin" aria-hidden="true" />{/if}{t.newVersion}
  </button>
  {#if open}
    <div class="absolute top-full right-0 z-30 mt-1 flex w-80 flex-col rounded-card border border-line-strong bg-paper p-1 shadow-paper" role="menu" aria-label={t.menuLabel}>
      <button type="button" role="menuitem" class="flex items-start gap-2.5 rounded-control px-3 py-2 text-left hover:bg-primary-subtle" onclick={addEmpty}>
        <FilePlus size={17} class="mt-0.5 shrink-0 text-ink-muted" aria-hidden="true" />
        <span class="flex flex-col"><span class="text-base text-ink">{t.emptyVersion}</span><span class="text-sm text-ink-muted">{t.emptyVersionHint}</span></span>
      </button>
      <button
        type="button"
        role="menuitem"
        class="flex items-start gap-2.5 rounded-control px-3 py-2 text-left hover:bg-primary-subtle disabled:opacity-50 disabled:hover:bg-transparent"
        disabled={!!blocked}
        title={blocked ?? undefined}
        onclick={generate}
      >
        <Sparkles size={17} class="mt-0.5 shrink-0 text-ink-muted" aria-hidden="true" />
        <span class="flex flex-col"><span class="text-base text-ink">{generateText}</span><span class="text-sm text-ink-muted">{blocked ?? t.generateHint}</span></span>
      </button>
    </div>
  {/if}
</span>
