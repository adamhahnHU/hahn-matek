<!--
  Matematikai Eszköztár (ADR-003 §5, SPEC §5.3): shown above the paper while a block is edited — it lives outside
  the scrolling sheet, so it can never cover the formula being edited. Row 1: text tools, new formula, undo, Kész.
  Row 2: the four math groups as tabs; row 3: large glyph buttons with a Hungarian label under each.
-->
<script lang="ts">
  import Bold from "@lucide/svelte/icons/bold";
  import Check from "@lucide/svelte/icons/check";
  import Italic from "@lucide/svelte/icons/italic";
  import List from "@lucide/svelte/icons/list";
  import ListOrdered from "@lucide/svelte/icons/list-ordered";
  import Redo2 from "@lucide/svelte/icons/redo-2";
  import Sigma from "@lucide/svelte/icons/sigma";
  import SquareSigma from "@lucide/svelte/icons/square-sigma";
  import Underline from "@lucide/svelte/icons/underline";
  import Undo2 from "@lucide/svelte/icons/undo-2";

  import { mathMarkup } from "../doc/math";
  import { hu } from "../i18n/hu";
  import { editing } from "./editing.svelte";
  import { RIBBON } from "./math/ribbon";
  import ToolButton from "./ui/ToolButton.svelte";

  const t = hu.editor.editing;
  const group = $derived(RIBBON.find((g) => g.id === editing.ribbonGroup) ?? RIBBON[0]!);
  const formulaOpen = $derived(editing.target === "math");
  /** Formula tiles stay hidden until a formula is focused or the teacher chooses the Képlet tools. */
  const toolsVisible = $derived(formulaOpen || editing.toolsOpen);
  const noTarget = $derived(editing.target === "none");

  /** True while more tiles are hidden behind the right edge: the strip then fades out there ("scroll for more"). */
  let moreRight = $state(false);
  let moreTextRight = $state(false);
  function tileStrip(el: HTMLElement, set: (more: boolean) => void = (v) => (moreRight = v)): { destroy(): void } {
    const update = () => set(el.scrollWidth - el.clientWidth - el.scrollLeft > 4);
    update();
    el.addEventListener("scroll", update, { passive: true });
    const ro = new ResizeObserver(update);
    ro.observe(el);
    for (const c of el.children) ro.observe(c);
    return {
      destroy() {
        el.removeEventListener("scroll", update);
        ro.disconnect();
      },
    };
  }
</script>

<div class="hm-ribbon border-b border-line bg-paper" data-hm-keep-editing role="toolbar" aria-label={t.ribbonLabel}>
  <div class="flex items-center gap-2 px-3 pt-1.5 pb-1">
    <div class="hm-scroll hm-fade-right flex min-w-0 flex-1 items-center gap-x-1 overflow-x-auto pb-0.5 [&>*]:shrink-0" class:hm-more={moreTextRight} use:tileStrip={(v) => (moreTextRight = v)}>
      <span class="mr-2 hidden shrink-0 text-sm font-semibold tracking-caps text-ink-muted uppercase wide:inline">{t.ribbonLabel}</span>
      <ToolButton icon={Bold} label={t.bold} pressed={editing.marks.bold} onclick={() => editing.command("bold")} title="Ctrl+B" />
      <ToolButton icon={Italic} label={t.italic} pressed={editing.marks.italic} onclick={() => editing.command("italic")} title="Ctrl+I" />
      <ToolButton icon={Underline} label={t.underline} pressed={editing.marks.underline} onclick={() => editing.command("underline")} title="Ctrl+U" />
      <span class="mx-1 h-6 w-px bg-line" aria-hidden="true"></span>
      <ToolButton icon={ListOrdered} label={t.subparts} title={t.subpartsTitle} pressed={editing.marks.orderedList} onclick={() => editing.command("orderedList")} />
      <ToolButton icon={List} label={t.bullets} pressed={editing.marks.bulletList} onclick={() => editing.command("bulletList")} />
      <span class="mx-1 h-6 w-px bg-line" aria-hidden="true"></span>
      <ToolButton icon={Sigma} label={t.insertFormula} title={t.insertFormulaTitle} onclick={() => editing.newFormula(false)} />
      <ToolButton icon={SquareSigma} label={t.insertDisplay} title={t.insertDisplayTitle} onclick={() => editing.newFormula(true)} />
      <span class="mx-1 h-6 w-px bg-line" aria-hidden="true"></span>
      <ToolButton icon={Undo2} label={t.undo} title="Ctrl+Z" disabled={!editing.marks.canUndo || formulaOpen} onclick={() => editing.command("undo")} />
      <ToolButton icon={Redo2} label={t.redo} title="Ctrl+Y" disabled={!editing.marks.canRedo || formulaOpen} onclick={() => editing.command("redo")} />
    </div>
    <!-- Képlet-eszközök and Kész stay pinned: the text tools scroll sideways in a narrow pane (fading out at the edge), these two never leave the screen. -->
    <div class="flex shrink-0 items-center gap-1">
    <ToolButton icon={Sigma} label={t.formulaTools} title={t.formulaToolsTitle} pressed={toolsVisible} onclick={() => (editing.toolsOpen = !editing.toolsOpen)} />
    <ToolButton icon={Check} label={t.done} title={t.doneTitle} variant="primary" onclick={() => editing.commit()} />
    </div>
  </div>

  {#if toolsVisible}
  <div class="flex flex-wrap items-end gap-1 border-t border-line px-3 pt-1" role="tablist" aria-label={t.ribbonLabel}>
    {#each RIBBON as g (g.id)}
      {@const on = g.id === group.id}
      <button
        type="button"
        role="tab"
        aria-selected={on}
        class="-mb-px shrink-0 rounded-t-control border border-b-0 px-3 py-1 text-base whitespace-nowrap transition-colors {on
          ? 'border-line bg-archive font-semibold text-ink'
          : 'border-transparent text-ink-muted hover:text-ink'}"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => (editing.ribbonGroup = g.id)}
      >
        {g.label}
      </button>
    {/each}
    <p class="ml-auto hidden shrink-0 pb-1.5 text-sm text-ink-muted wide:block" aria-live="polite">{noTarget ? t.noTargetHint : formulaOpen ? t.formulaActiveHint : t.formulaHint}</p>
  </div>

  {#key group.id}
  <div class="hm-scroll hm-fade-right flex gap-1 overflow-x-auto border-t border-line bg-archive px-3 py-1.5" class:hm-more={moreRight} role="group" aria-label={group.label} use:tileStrip>
    {#each group.items as it (it.key)}
      {@const markup = mathMarkup(it.glyph)}
      <button
        type="button"
        class="hm-rbtn flex min-h-[50px] min-w-[52px] shrink-0 flex-col items-center justify-between gap-0.5 rounded-control border border-line bg-paper px-1.5 pt-1 pb-0.5 text-ink transition-colors hover:border-primary hover:bg-primary-subtle disabled:opacity-45"
        class:min-w-[76px]={it.big}
        title={noTarget ? t.noTargetHint : it.tip}
        aria-label={it.tip}
        disabled={noTarget}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => editing.insertMath(it.template)}
      >
        <!-- eslint-disable-next-line svelte/no-at-html-tags -- MathLive markup of our own fixed glyph templates -->
        <span class="hm-rglyph flex flex-1 items-center" aria-hidden="true">{@html markup ?? ""}</span>
        <span class="text-sm leading-tight text-ink-muted">{it.label}</span>
      </button>
    {/each}
  </div>
  {/key}
  {/if}
</div>

<style>
  /* Fade the last visible tile out (a mask, not a colour gradient) while more tiles wait to the right. */
  .hm-fade-right.hm-more {
    mask-image: linear-gradient(to right, #000 calc(100% - 56px), transparent 100%);
  }
  /* The tile row scrolls sideways when the pane is narrow: a classic, always visible scrollbar shows that there is more. */
  .hm-scroll::-webkit-scrollbar {
    height: 10px;
  }
  .hm-scroll::-webkit-scrollbar-track {
    background: var(--color-desk);
    border-radius: 4px;
  }
  .hm-scroll::-webkit-scrollbar-thumb {
    background: var(--color-line-strong);
    border-radius: 4px;
  }
  .hm-scroll > :global(*) {
    flex-shrink: 0;
  }
  .hm-rglyph {
    font-size: 18px;
    line-height: 1;
    min-height: 22px;
  }
  .hm-rglyph :global(.ML__latex) {
    pointer-events: none;
  }
</style>
