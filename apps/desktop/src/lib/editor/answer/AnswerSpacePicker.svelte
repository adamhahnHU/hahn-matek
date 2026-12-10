<!--
  Válaszhely: one labelled button ("Válaszhely: 6 sor ▾") that opens a panel with the kinds as picture + name + one-line
  description tiles and the settings of the chosen kind. Used under every task (one button per sub-part), in the sheet
  form and in Beállítások → Nyomtatás.
  The panel lives in a body-level layer with fixed positioning: it never gets clipped by the scrolling desk, opens up
  or down by the available room, scrolls inside when it is taller than the window and follows scrolling / resizing.
  `value === null` means "Alapértelmezés" (only offered when `allowDefault`); `fallback` is what that resolves to.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { tick } from "svelte";

  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import Button from "../../components/Button.svelte";
  import Checkbox from "../../components/Checkbox.svelte";
  import SegmentedControl from "../../components/SegmentedControl.svelte";
  import TextField from "../../components/TextField.svelte";
  import { hu } from "../../i18n/hu";
  import { ui } from "../../state/ui.svelte";
  import {
    ANSWER_KINDS,
    AXIS_LIMIT,
    STRUCTURED_KINDS,
    HEIGHT_PRESETS,
    MAX_LINES,
    MIN_LINES,
    answerSummary,
    clamp,
    hasKey,
    heightMm,
    presetOf,
    stepLines,
    stepRange,
    switchKind,
    withHeightPreset,
    type AxisKey,
    type HeightPresetId,
  } from "../answer-space";
  import AnswerGlyph from "./AnswerGlyph.svelte";
  import AnswerSpacePreview from "./AnswerSpacePreview.svelte";
  import BoxPlotEditor from "./BoxPlotEditor.svelte";
  import ChoiceEditor from "./ChoiceEditor.svelte";
  import FigureEditor from "./FigureEditor.svelte";
  import GridEditor from "./GridEditor.svelte";
  import Stepper from "./Stepper.svelte";
  import TrueFalseEditor from "./TrueFalseEditor.svelte";
  import ValueTableEditor from "./ValueTableEditor.svelte";

  interface Props {
    value: AnswerSpace | null;
    /** What "Alapértelmezés" resolves to (or the value shown when `value` is null). */
    fallback: AnswerSpace;
    onchange: (value: AnswerSpace | null) => void;
    /** Offer the "Alapértelmezés (a lap beállítása szerint)" choice. */
    allowDefault?: boolean;
    /** Button text before the colon (defaults to "Válaszhely"). A label ending in ")" such as "a)" has no colon. */
    label?: string;
    /** Text of the "default" choice (defaults to "Alapértelmezés (a lap beállítása szerint)"). */
    defaultLabel?: string;
    /** Hover hint for the button. */
    title?: string;
    /**
     * Offer the structured kinds with an answer key (Ábra, Táblázat, Doboz-ábra, Betűjel, Igaz/Hamis; ADR-027).
     * Only for a task's own spaces, not for the sheet-wide or print-preference default.
     */
    structured?: boolean;
    /** Statements / sub-parts found in the task text: the starting count of an Igaz/Hamis row. */
    statements?: number;
    /** The task text, handed to the Diagram Studio when a figure is edited. */
    context?: unknown;
  }

  let { value, fallback, onchange, allowDefault = false, label, defaultLabel, title, structured = false, statements = 0, context }: Props = $props();

  const a = hu.editor.answer;
  const uid = $props.id();

  let open = $state(false);
  let trigger: HTMLButtonElement | undefined = $state();
  let panel: HTMLDivElement | undefined = $state();
  let activeAnchor: HTMLElement | null = null;
  let pos = $state({ left: 8, top: 8, maxHeight: 400 });

  /** Moves the node to <body> so no scrolling or overflow-hidden ancestor can clip it. */
  function portal(node: HTMLElement): { destroy: () => void } {
    document.body.appendChild(node);
    return { destroy: () => node.remove() };
  }

  const MARGIN = 8;
  const GAP = 6;

  /**
   * Places the popover directly below or above the active anchor (the clicked answer space on the paper, or the
   * AnswerBar trigger button), strictly clamped inside the viewport so it is never cut off at the bottom or top.
   */
  function place(): void {
    if (!trigger || !panel) return;
    const anchor = activeAnchor?.isConnected ? activeAnchor : trigger;
    const r = anchor.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = panel.offsetWidth;
    const maxViewportH = Math.max(160, vh - 2 * MARGIN);
    const natural = panel.scrollHeight;
    const panelH = Math.min(natural, maxViewportH);

    // Clamp the anchor's vertical bounds into the visible viewport so off-screen triggers never produce off-screen popovers.
    const rTop = clamp(r.top, MARGIN, vh - MARGIN);
    const rBottom = clamp(r.bottom, MARGIN, vh - MARGIN);
    const below = vh - MARGIN - (rBottom + GAP);
    const above = rTop - GAP - MARGIN;
    const left = clamp(r.left, MARGIN, Math.max(MARGIN, vw - width - MARGIN));

    if (panelH <= below) {
      pos = { left, top: rBottom + GAP, maxHeight: below };
    } else if (panelH <= above) {
      pos = { left, top: Math.max(MARGIN, rTop - GAP - panelH), maxHeight: above };
    } else if (below >= above && below >= 220) {
      pos = { left, top: rBottom + GAP, maxHeight: below };
    } else if (above >= 220) {
      const h = Math.min(natural, above);
      pos = { left, top: Math.max(MARGIN, rTop - GAP - h), maxHeight: above };
    } else {
      // Very tight viewport or giant anchor: center vertically around the anchor's visible midpoint, clamped strictly in view.
      const mid = (rTop + rBottom) / 2;
      const top = clamp(Math.round(mid - panelH / 2), MARGIN, Math.max(MARGIN, vh - MARGIN - panelH));
      pos = { left, top, maxHeight: maxViewportH };
    }
  }

  function close(): void {
    open = false;
    activeAnchor = null;
  }

  /** Imperatively opens (or toggles) the popover anchored to a specific answer space preview element on the sheet. */
  export async function openAt(anchor?: HTMLElement | null): Promise<void> {
    const nextAnchor = anchor ?? null;
    if (open && activeAnchor === nextAnchor) {
      close();
      return;
    }
    activeAnchor = nextAnchor;
    open = true;
    await tick();
    place();
  }

  async function toggle(): Promise<void> {
    if (open) {
      close();
      return;
    }
    activeAnchor = null;
    open = true;
    await tick();
    place();
  }

  const shown = $derived(value ?? fallback);
  const summary = $derived(answerSummary(shown));
  const kindNow = $derived(value ? value.kind : null);

  // The panel grows and shrinks with the chosen kind: re-place it, and whenever the window or a scroller moves.
  $effect(() => {
    if (!open) return;
    void shown;
    void tick().then(place);
  });
  // The Diagram Studio (Ábra → "Üres ábra szerkesztése") is a modal dialog: make way for it.
  $effect(() => {
    if (open && ui.diagramStudio) close();
  });
  $effect(() => {
    if (!open) return;
    const again = (): void => place();
    window.addEventListener("resize", again);
    window.addEventListener("scroll", again, true);
    return () => {
      window.removeEventListener("resize", again);
      window.removeEventListener("scroll", again, true);
    };
  });

  function pickKind(kind: (typeof ANSWER_KINDS)[number]): void {
    onchange(switchKind(shown, kind, { statements }));
  }

  const presetOptions = HEIGHT_PRESETS.map((p) => ({ value: p.id as string, label: a.presets[p.id] }));

  function setPreset(id: string): void {
    onchange(withHeightPreset(shown, id as HeightPresetId));
  }

  function axis(key: AxisKey, delta: -1 | 1): void {
    if (shown.kind === "coordinate") onchange(stepRange(shown, key, delta));
  }

  function onWindowPointer(e: PointerEvent): void {
    const t = e.target as Node;
    if (open && !trigger?.contains(t) && !panel?.contains(t) && !activeAnchor?.contains(t)) close();
  }

  function onWindowKey(e: KeyboardEvent): void {
    if (e.key === "Escape" && open) {
      e.stopPropagation();
      close();
      trigger?.focus();
    }
  }

  const triggerText = $derived(`${label ?? a.label}${(label ?? a.label).endsWith(")") ? "" : ":"}`);
  const wide = $derived(["value_table", "table", "figure", "box_plot_template"].includes(shown.kind));
  const keyed = $derived(value === null ? null : hasKey(shown));
  /** With two rows of tiles and a kind's settings open, the tiles drop their descriptions (kept as hover text). */
  const compact = $derived(structured && kindNow !== null && kindNow !== "none");
</script>

<svelte:window onpointerdown={onWindowPointer} onkeydown={onWindowKey} />

<span class="relative inline-flex" role="presentation">
  <button
    bind:this={trigger}
    type="button"
    data-answer-trigger
    class="inline-flex h-8 items-center gap-2 rounded-control border border-line-strong bg-paper px-3 text-base whitespace-nowrap text-ink transition-colors hover:bg-archive active:bg-desk"
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-controls="answer-{uid}"
    title={title ?? a.buttonTitle}
    onclick={() => void toggle()}
  >
    <span>{triggerText} <span class="font-semibold">{summary.charAt(0).toLowerCase() + summary.slice(1)}</span></span>
    <ChevronDown size={15} aria-hidden="true" class="text-ink-muted" />
  </button>
</span>

{#if open}
  <div
    use:portal
    bind:this={panel}
    id="answer-{uid}"
    role="dialog"
    data-hm-keep-editing
    aria-label={a.popoverLabel}
    class="fixed z-50 flex flex-col gap-3 overflow-y-auto rounded-card border border-line-strong bg-paper p-3 text-ink shadow-paper {wide ? 'w-[44rem]' : 'w-[27rem]'} max-w-[calc(100vw-16px)]"
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:max-height="{pos.maxHeight}px"
  >
    {#if allowDefault}
      <label
        class="flex cursor-pointer items-start gap-2.5 rounded-control border px-3 py-2 text-base {value === null ? 'border-primary bg-primary-subtle' : 'border-line hover:bg-archive'}"
      >
        <input type="radio" class="mt-0.5 size-[18px] accent-primary" name="answer-default-{uid}" checked={value === null} onchange={() => onchange(null)} />
        <span class="flex flex-col">
          <span class="font-semibold">{defaultLabel ?? a.defaultOption}</span>
          <span class="text-sm text-ink-muted">{a.defaultNow(answerSummary(fallback).toLowerCase())}</span>
        </span>
      </label>
    {/if}

    {#snippet tiles(kinds: typeof ANSWER_KINDS, groupLabel: string)}
      <div role="group" aria-label={groupLabel} class="grid {compact ? (wide ? 'grid-cols-4 gap-1.5' : 'grid-cols-3 gap-1.5') : 'grid-cols-2 gap-2'}">
        {#each kinds as kind (kind)}
          {@const on = kindNow === kind}
          <button
            type="button"
            aria-pressed={on}
            data-answer-kind={kind}
            title={compact ? a.kindHints[kind] : undefined}
            class="flex items-center rounded-control border text-left leading-tight {compact ? 'gap-1.5 px-1.5 py-1' : 'gap-2.5 px-2 py-1'} {on
              ? 'border-primary bg-primary-subtle text-primary'
              : 'border-line text-ink hover:bg-archive'}"
            onclick={() => pickKind(kind)}
          >
            <AnswerGlyph {kind} small={compact} />
            <span class="flex min-w-0 flex-col">
              <span class="text-base font-semibold">{a.kinds[kind]}</span>
              {#if !compact}<span class="text-sm font-normal text-ink-muted">{a.kindHints[kind]}</span>{/if}
            </span>
          </button>
        {/each}
      </div>
    {/snippet}
    {@render tiles(ANSWER_KINDS, a.kindLabel)}
    {#if structured}
      <div class="flex flex-col gap-1.5">
        <span class="text-sm font-semibold text-ink-muted">{a.structuredLabel}</span>
        {@render tiles(STRUCTURED_KINDS, a.structuredLabel)}
      </div>
    {/if}

    {#if kindNow && kindNow !== "none"}
      <div class="flex flex-col gap-2.5 border-t border-line pt-3">
        {#if shown.kind === "lines"}
          <div class="flex items-center justify-between gap-3">
            <span class="text-base font-semibold">{a.rowsCount}</span>
            <Stepper
              value={shown.count}
              text={a.rows(shown.count)}
              lessLabel={a.fewer}
              moreLabel={a.more}
              min={MIN_LINES}
              max={MAX_LINES}
              onstep={(d) => onchange({ kind: "lines", count: stepLines(shown.count, d) })}
            />
          </div>
        {:else if shown.kind === "grid" || shown.kind === "blank"}
          {@const mm = heightMm(shown) ?? 60}
          <div class="flex flex-col gap-2">
            <span class="text-base font-semibold">{a.sizeLabel}</span>
            <SegmentedControl label={a.sizeLabel} options={presetOptions} value={presetOf(mm) ?? ""} onchange={setPreset} />
            <div class="flex items-center justify-between gap-3">
              <span class="text-base">{a.customSize}</span>
              <Stepper
                value={mm}
                text={a.mm(mm)}
                lessLabel={a.shorter}
                moreLabel={a.taller}
                min={10}
                max={200}
                onstep={(d) => onchange({ ...shown, height_mm: clamp(mm + d * 5, 10, 200) })}
              />
            </div>
          </div>
        {:else if shown.kind === "coordinate"}
          {#each [{ name: a.rangeX, full: a.xAxis, lo: "x_min", hi: "x_max", from: shown.x_min, to: shown.x_max }, { name: a.rangeY, full: a.yAxis, lo: "y_min", hi: "y_max", from: shown.y_min, to: shown.y_max }] as row (row.name)}
            <div class="flex items-center justify-between gap-2">
              <span class="w-6 shrink-0 text-base font-semibold" title={row.full}>{row.name}</span>
              <Stepper value={row.from} text={String(row.from).replace("-", "−")} lessLabel="{row.full}: {a.smaller} {a.from}" moreLabel="{row.full}: {a.larger} {a.from}" min={-AXIS_LIMIT} max={AXIS_LIMIT} onstep={(d) => axis(row.lo as AxisKey, d)} />
              <span aria-hidden="true">…</span>
              <Stepper value={row.to} text={String(row.to).replace("-", "−")} lessLabel="{row.full}: {a.smaller} {a.to}" moreLabel="{row.full}: {a.larger} {a.to}" min={-AXIS_LIMIT} max={AXIS_LIMIT} onstep={(d) => axis(row.hi as AxisKey, d)} />
            </div>
          {/each}
          <p class="text-sm text-ink-muted">{a.axisHint}</p>
          <div class="mx-auto w-full max-w-64 rounded-control border border-line bg-paper px-2 pb-2" style="--mm: 1px">
            <AnswerSpacePreview space={shown} />
          </div>
        {:else if shown.kind === "value_table"}
          <ValueTableEditor table={shown} {onchange} />
        {:else if shown.kind === "short_answer"}
          {@const sa = shown}
          <div class="grid grid-cols-2 gap-2.5">
            <TextField
              label={a.label2}
              placeholder={a.labelPlaceholder}
              maxlength={40}
              bind:value={() => sa.label ?? "", (v) => onchange({ ...sa, label: v.trim() === "" ? null : v })}
            />
            <TextField label={a.unit} placeholder={a.unitPlaceholder} maxlength={12} bind:value={() => sa.unit ?? "", (v) => onchange({ ...sa, unit: v.trim() === "" ? null : v.trim() })} />
          </div>
          <div class="flex flex-col gap-0.5">
            <Checkbox label={a.boxed} checked={sa.boxed} onchange={(c) => onchange({ ...sa, boxed: c })} />
            <p class="pl-7 text-sm text-ink-muted">{a.boxedHint}</p>
          </div>
          <div class="rounded-control border border-line bg-paper px-3 pb-3" style="--mm: 1px"><AnswerSpacePreview space={sa} /></div>
        {:else if shown.kind === "choice"}
          <ChoiceEditor space={shown} {onchange} />
          <div class="rounded-control border border-line bg-paper px-3 pb-3"><AnswerSpacePreview space={shown} /></div>
        {:else if shown.kind === "true_false"}
          <TrueFalseEditor space={shown} {onchange} />
          <div class="rounded-control border border-line bg-paper px-3 pb-3"><AnswerSpacePreview space={shown} /></div>
        {:else if shown.kind === "table"}
          <GridEditor table={shown} {onchange} />
        {:else if shown.kind === "box_plot_template"}
          <BoxPlotEditor space={shown} {onchange} />
          <div class="rounded-control border border-line bg-paper px-3 pb-3"><AnswerSpacePreview space={shown} /></div>
        {:else if shown.kind === "figure"}
          <FigureEditor space={shown} {onchange} {context} />
        {/if}
        {#if keyed === false}
          <p class="text-sm text-ink-muted" data-no-key>{a.noKeyHint}</p>
        {/if}
      </div>
    {/if}

    <div class="flex justify-end">
      <Button variant="secondary" label={a.close} onclick={() => ((open = false), trigger?.focus())} />
    </div>
  </div>
{/if}
