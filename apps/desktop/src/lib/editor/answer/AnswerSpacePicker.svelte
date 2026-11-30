<!--
  Válaszhely: one labelled button ("Válaszhely: 6 sor ▾") that opens a small panel with the kinds as text + mini
  picture tiles and one simple size control. Used under every task, in the sheet form and in Beállítások → Nyomtatás.
  `value === null` means "Alapértelmezés" (only offered when `allowDefault`); `fallback` is what that resolves to.
-->
<script lang="ts">
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import { tick } from "svelte";

  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import Button from "../../components/Button.svelte";
  import SegmentedControl from "../../components/SegmentedControl.svelte";
  import TextField from "../../components/TextField.svelte";
  import { hu } from "../../i18n/hu";
  import {
    ANSWER_KINDS,
    AXIS_LIMIT,
    HEIGHT_PRESETS,
    MAX_LINES,
    MAX_TABLE_COLUMNS,
    MIN_LINES,
    MIN_TABLE_COLUMNS,
    answerSummary,
    presetOf,
    stepLines,
    stepRange,
    stepTableColumns,
    switchKind,
    withHeightPreset,
    type AxisKey,
    type HeightPresetId,
  } from "../answer-space";
  import AnswerGlyph from "./AnswerGlyph.svelte";
  import AnswerMathField from "./AnswerMathField.svelte";
  import Stepper from "./Stepper.svelte";

  interface Props {
    value: AnswerSpace | null;
    /** What "Alapértelmezés" resolves to (or the value shown when `value` is null). */
    fallback: AnswerSpace;
    onchange: (value: AnswerSpace | null) => void;
    /** Offer the "Alapértelmezés (a lap beállítása szerint)" choice. */
    allowDefault?: boolean;
    /** Button text before the colon (defaults to "Válaszhely"). */
    label?: string;
    /** Text of the "default" choice (defaults to "Alapértelmezés (a lap beállítása szerint)"). */
    defaultLabel?: string;
    /** Hover hint for the button. */
    title?: string;
    /** Open the panel to the right edge of the button instead of the left. */
    alignRight?: boolean;
  }

  let { value, fallback, onchange, allowDefault = false, label, defaultLabel, title, alignRight = false }: Props = $props();

  const a = hu.editor.answer;
  const uid = $props.id();

  let open = $state(false);
  let up = $state(false);
  let root: HTMLSpanElement | undefined = $state();
  let panel: HTMLDivElement | undefined = $state();

  /** Opens below the button, or above it when there is more room there (the desk scrolls, the panel follows). */
  async function toggle(): Promise<void> {
    if (open) {
      open = false;
      return;
    }
    const r = root?.getBoundingClientRect();
    const area = root?.closest(".hm-desk")?.getBoundingClientRect();
    if (r) {
      const below = (area?.bottom ?? window.innerHeight) - r.bottom;
      const above = r.top - (area?.top ?? 0);
      up = below < 400 && above > below;
    }
    open = true;
    await tick();
    panel?.scrollIntoView({ block: "nearest" });
  }

  const shown = $derived(value ?? fallback);
  const summary = $derived(answerSummary(shown));
  // Switching the kind changes the panel's height (axis, columns…): keep the whole panel on screen.
  $effect(() => {
    void shown.kind;
    if (open) void tick().then(() => panel?.scrollIntoView({ block: "nearest" }));
  });
  const kindNow = $derived(value ? value.kind : null);

  function pickKind(kind: (typeof ANSWER_KINDS)[number]): void {
    onchange(switchKind(shown, kind));
  }

  const presetOptions = HEIGHT_PRESETS.map((p) => ({ value: p.id as string, label: a.presets[p.id] }));

  function setPreset(id: string): void {
    onchange(withHeightPreset(shown, id as HeightPresetId));
  }

  function axis(key: AxisKey, delta: -1 | 1): void {
    if (shown.kind === "coordinate") onchange(stepRange(shown, key, delta));
  }

  function setCell(i: number, latex: string): void {
    if (shown.kind !== "value_table") return;
    const values = shown.values.slice();
    values[i] = latex;
    onchange({ ...shown, values });
  }

  function onWindowPointer(e: PointerEvent): void {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }

  function onKey(e: KeyboardEvent): void {
    if (e.key === "Escape" && open) {
      e.stopPropagation();
      open = false;
      root?.querySelector<HTMLElement>("[data-answer-trigger]")?.focus();
    }
  }
</script>

<svelte:window onpointerdown={onWindowPointer} />

<span bind:this={root} class="relative inline-flex" role="presentation" onkeydown={onKey}>
  <button
    type="button"
    data-answer-trigger
    class="inline-flex h-8 items-center gap-2 rounded-control border border-line-strong bg-paper px-3 text-base whitespace-nowrap text-ink transition-colors hover:bg-archive active:bg-desk"
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-controls="answer-{uid}"
    title={title ?? a.buttonTitle}
    onclick={() => void toggle()}
  >
    <span>{label ?? a.label}: <span class="font-semibold">{summary.charAt(0).toLowerCase() + summary.slice(1)}</span></span>
    <ChevronDown size={15} aria-hidden="true" class="text-ink-muted" />
  </button>

  {#if open}
    <div
      bind:this={panel}
      id="answer-{uid}"
      role="dialog"
      aria-label={a.popoverLabel}
      class="absolute z-30 flex max-h-[min(26rem,calc(100vh-14rem))] w-[24rem] max-w-[calc(100vw-2rem)] overflow-y-auto {up ? 'bottom-full mb-1' : 'top-full mt-1'} flex-col gap-3 rounded-card border border-line-strong bg-paper p-3 text-ink shadow-paper {alignRight ? 'right-0' : 'left-0'}"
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

      <div role="group" aria-label={a.kindLabel} class="grid grid-cols-3 gap-2">
        {#each ANSWER_KINDS as kind (kind)}
          {@const on = kindNow === kind}
          <button
            type="button"
            aria-pressed={on}
            class="flex min-h-[4.6rem] flex-col items-center justify-start gap-1 rounded-control border px-1.5 py-1.5 text-center text-sm leading-tight {on
              ? 'border-primary bg-primary-subtle font-semibold text-primary'
              : 'border-line text-ink hover:bg-archive'}"
            onclick={() => pickKind(kind)}
          >
            <AnswerGlyph {kind} />
            <span>{a.kinds[kind]}</span>
          </button>
        {/each}
      </div>

      {#if kindNow}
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
            <div class="flex flex-col gap-1.5">
              <span class="text-base font-semibold">{a.height}</span>
              <SegmentedControl label={a.height} options={presetOptions} value={presetOf(shown.height_mm) ?? ""} onchange={setPreset} />
              {#if presetOf(shown.height_mm) === null}<span class="text-sm text-ink-muted">{a.mm(shown.height_mm)}</span>{/if}
            </div>
          {:else if shown.kind === "coordinate"}
            {#each [{ name: a.xAxis, lo: "x_min", hi: "x_max", from: shown.x_min, to: shown.x_max }, { name: a.yAxis, lo: "y_min", hi: "y_max", from: shown.y_min, to: shown.y_max }] as row (row.name)}
              <div class="flex items-center justify-between gap-2">
                <span class="w-20 shrink-0 text-base font-semibold">{row.name}</span>
                <Stepper value={row.from} lessLabel="{row.name}: {a.smaller} {a.from}" moreLabel="{row.name}: {a.larger} {a.from}" min={-AXIS_LIMIT} max={AXIS_LIMIT} onstep={(d) => axis(row.lo as AxisKey, d)} />
                <span aria-hidden="true">…</span>
                <Stepper value={row.to} lessLabel="{row.name}: {a.smaller} {a.to}" moreLabel="{row.name}: {a.larger} {a.to}" min={-AXIS_LIMIT} max={AXIS_LIMIT} onstep={(d) => axis(row.hi as AxisKey, d)} />
              </div>
            {/each}
          {:else if shown.kind === "value_table"}
            {@const t = shown}
            <div class="flex items-center justify-between gap-3">
              <span class="text-base font-semibold">{a.columns}</span>
              <Stepper
                value={t.values.length}
                lessLabel={a.fewer}
                moreLabel={a.more}
                min={MIN_TABLE_COLUMNS}
                max={MAX_TABLE_COLUMNS}
                onstep={(d) => onchange(stepTableColumns(t, d))}
              />
            </div>
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
              <span class="inline-flex items-center gap-2 text-base">{a.firstRow}<AnswerMathField value={t.header} label={a.firstRow} width="3.6em" onchange={(v) => onchange({ ...t, header: v })} /></span>
              <span class="inline-flex items-center gap-2 text-base">{a.secondRow}<AnswerMathField value={t.row_label} label={a.secondRow} width="4.6em" onchange={(v) => onchange({ ...t, row_label: v })} /></span>
            </div>
            <div class="flex flex-col gap-1">
              <span class="text-base font-semibold">{a.values}</span>
              <div class="flex flex-wrap gap-1.5">
                {#each t.values as v, i (i)}
                  <AnswerMathField value={v} label={a.cellAria(i + 1)} width="3.4em" onchange={(l) => setCell(i, l)} />
                {/each}
              </div>
            </div>
          {:else if shown.kind === "short_answer"}
            {@const sa = shown}
            <TextField label={a.unit} placeholder={a.unitPlaceholder} maxlength={12} bind:value={() => sa.unit ?? "", (v) => onchange({ kind: "short_answer", unit: v.trim() === "" ? null : v.trim() })} />
          {/if}
        </div>
      {/if}

      <div class="flex justify-end">
        <Button variant="secondary" label={a.close} onclick={() => (open = false)} />
      </div>
    </div>
  {/if}
</span>
