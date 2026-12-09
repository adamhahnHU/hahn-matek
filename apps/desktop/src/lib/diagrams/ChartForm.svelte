<!--
  Builder F: statistical charts (ADR-022). Standalone form with a stable `{ spec, problem, onChange }` API: it never
  mutates `spec`, it hands every change to `onChange` as a new spec (so a re-skinned UI can reuse it unchanged).
-->
<script lang="ts">
  import { untrack } from "svelte";
  import Plus from "@lucide/svelte/icons/plus";
  import ClipboardPaste from "@lucide/svelte/icons/clipboard-paste";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { ChartBlank } from "../bindings/ChartBlank";
  import type { ChartType } from "../bindings/ChartType";
  import type { Fill } from "../bindings/Fill";
  import type { PieLabel } from "../bindings/PieLabel";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import {
    CHART_TYPES,
    FILLS,
    MAX_CATEGORIES,
    MAX_PIE,
    MAX_POINTS,
    MAX_SERIES,
    allowsSeries,
    fiveNumber,
    fillAt,
    fillCount,
    parseRaw,
    removeFill,
    setFill,
    suggestScale,
    switchChartType,
    usesCategories,
    type ChartSpecT,
  } from "./forms";
  import Group from "./Group.svelte";
  import NumberField from "./NumberField.svelte";
  import { fill, formatHu } from "./num";
  import type { Problem } from "./problems";
  import { applyProblemData, fitsChart, takenCount, type ProblemData } from "./fromProblem";

  interface Props {
    spec: ChartSpecT;
    problem: Problem | null;
    onChange: (next: ChartSpecT) => void;
    /** Data found in the problem text, offered as "Adatok a feladatból". */
    source?: ProblemData | null;
  }

  let { spec, problem, onChange, source = null }: Props = $props();
  const offer = $derived(source && fitsChart(spec, source) ? source : null);
  /** The chart type the problem's data was last taken for (the note resets when the type changes). */
  let takenFor: ChartType | null = $state(null);
  const counted = $derived(offer ? takenCount(spec, offer) : null);

  function takeFromProblem() {
    if (!offer) return;
    const next: ChartSpecT = structuredClone($state.snapshot(spec) as ChartSpecT);
    applyProblemData(next, $state.snapshot(offer) as ProblemData);
    if (next.chart === "box_plot") {
      rawText = formatRaw(next.raw);
      rawProblem = false;
    }
    onChange(next);
    takenFor = next.chart;
  }
  const T = hu.diagrams.chart;
  const BLANKS: readonly ChartBlank[] = ["none", "axes_only", "values_hidden"];
  const uid = $props.id();

  const has = (f: string) => problem?.fields.includes(f) ?? false;
  const cats = $derived(usesCategories(spec.chart));
  const maxRows = $derived(spec.chart === "pie" ? MAX_PIE : MAX_CATEGORIES);
  const multi = $derived(allowsSeries(spec.chart));
  const fillNames = $derived(
    Array.from({ length: fillCount(spec) }, (_, i) =>
      spec.chart === "pie"
        ? spec.categories[i] || fill(T.categoryN, { n: i + 1 })
        : spec.series[i]?.name || fill(T.seriesNameN, { n: i + 1 }),
    ),
  );

  /** Applies a change to a copy of the spec and hands it over. */
  function patch(change: (s: ChartSpecT) => void) {
    const next: ChartSpecT = structuredClone($state.snapshot(spec) as ChartSpecT);
    change(next);
    onChange(next);
  }

  function addRow() {
    patch((s) => {
      s.categories.push(fill(T.categoryN, { n: s.categories.length + 1 }));
      for (const x of s.series) x.values.push(0);
    });
  }

  function removeRow(i: number) {
    patch((s) => {
      if (s.chart === "pie") removeFill(s, i);
      s.categories.splice(i, 1);
      for (const x of s.series) x.values.splice(i, 1);
    });
  }

  function addSeries() {
    patch((s) => s.series.push({ name: fill(T.seriesNameN, { n: s.series.length + 1 }), values: s.categories.map(() => 0) }));
  }

  // Box plot: raw numbers typed as text, or the five-number summary.
  let rawText = $state(untrack(() => formatRaw(spec.raw)));
  let rawProblem = $state(false);
  const fromSummary = $derived(spec.chart === "box_plot" && spec.raw.length === 0 && !!spec.five_number);

  function formatRaw(v: number[]): string {
    return v.map((x) => formatHu(x)).join("; ");
  }

  function onRaw(text: string) {
    rawText = text;
    const v = parseRaw(text);
    rawProblem = v === null;
    if (v) patch((s) => (s.raw = v));
  }

  function setBoxMode(mode: "raw" | "summary") {
    if (mode === "summary") {
      patch((s) => {
        s.five_number = fiveNumber(s.raw) ?? [0, 2, 5, 7, 10];
        s.raw = [];
      });
    } else {
      patch((s) => {
        s.raw = s.five_number ? [...s.five_number] : [2, 3, 5, 7, 9];
        delete s.five_number;
        rawText = formatRaw(s.raw);
      });
    }
  }

  function setOwnScale(axis: "y" | "x", on: boolean) {
    patch((s) => {
      if (!on) {
        delete s[`${axis}_min`];
        delete s[`${axis}_max`];
        delete s[`${axis}_step`];
        return;
      }
      const values =
        axis === "x"
          ? s.points.map((q) => q[0])
          : s.chart === "scatter"
            ? s.points.map((q) => q[1])
            : s.chart === "box_plot"
              ? (s.raw.length ? s.raw : (s.five_number ?? []))
              : s.series.flatMap((x) => x.values);
      // Bars start at 0 (ADR-022 §3), so their own scale always contains 0.
      const bars = axis === "y" && (s.chart === "bar" || s.chart === "grouped_bar" || s.chart === "histogram");
      const sc = suggestScale(bars ? [0, ...values] : values);
      s[`${axis}_min`] = sc.min;
      s[`${axis}_max`] = sc.max;
      s[`${axis}_step`] = sc.step;
    });
  }

  const SUMMARY_KEYS = ["min", "q1", "median", "q3", "max"] as const;
  const scaleAxes = $derived<readonly ("x" | "y")[]>(spec.chart === "scatter" ? ["y", "x"] : ["y"]);
</script>

<Group legend={T.typeGroup}>
  <Select
    label={T.typeGroup}
    value={spec.chart}
    items={CHART_TYPES.map((t) => ({ value: t, label: T.types[t] }))}
    onchange={(v) => onChange(switchChartType($state.snapshot(spec) as ChartSpecT, v as ChartType))}
  />
  {#if offer}
    <div class="flex flex-wrap items-center gap-3">
      <Button variant="secondary" icon={ClipboardPaste} label={T.fromProblem} onclick={takeFromProblem} />
      <span class="text-base text-ink-muted" role="status">
        {takenFor === spec.chart
          ? T.fromProblemDone
          : offer.kind === "table"
            ? fill(T.fromProblemTable, { n: offer.categories.length })
            : fill(T.fromProblemList, { n: offer.values.length })}
        {#if counted && counted.kept < counted.total} {fill(T.fromProblemCut, { n: counted.kept })}{/if}
      </span>
    </div>
  {/if}
</Group>

{#if cats}
  <Group legend={T.dataGroup} hint={T.dataHint} problem={has("data") ? (problem?.message ?? null) : null} wide>
    <div class="overflow-x-auto">
      <table class="w-full border-collapse text-base">
        <thead>
          <tr>
            <th scope="col" class="px-1 pb-1 text-left font-semibold text-ink">{T.category}</th>
            {#each spec.series as s, si (si)}
              <th scope="col" class="px-1 pb-1 text-left font-normal">
                {#if multi || spec.series.length > 1}
                  <TextField
                    label={fill(T.seriesNameN, { n: si + 1 })}
                    bind:value={() => s.name, (v) => patch((x) => (x.series[si]!.name = v))}
                  />
                {:else}
                  <span class="font-semibold text-ink">{T.value}</span>
                {/if}
              </th>
            {/each}
            <th scope="col"><span class="sr-only">{T.removeRow}</span></th>
          </tr>
        </thead>
        <tbody>
          {#each spec.categories as c, i (i)}
            <tr class="border-t border-line">
              <td class="px-1 py-1">
                <input
                  aria-label={fill(T.categoryN, { n: i + 1 })}
                  value={c}
                  oninput={(e) => {
                    const v = e.currentTarget.value;
                    patch((s) => (s.categories[i] = v));
                  }}
                  class="h-9 w-full min-w-28 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
                />
              </td>
              {#each spec.series as s, si (si)}
                <td class="px-1 py-1">
                  <NumberField
                    compact
                    label={fill(T.valueOf, { series: s.name || T.value })}
                    bind:value={() => s.values[i] ?? 0, (v) => patch((x) => (x.series[si]!.values[i] = v))}
                    invalid={has("data")}
                    class="[&>label]:sr-only"
                  />
                </td>
              {/each}
              <td class="px-1 py-1 text-right">
                <Button
                  variant="ghost"
                  icon={Trash2}
                  label={T.removeRow}
                  aria-label={fill(T.removeRowNamed, { name: c || fill(T.categoryN, { n: i + 1 }) })}
                  disabled={spec.categories.length <= 1}
                  onclick={() => removeRow(i)}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <Button icon={Plus} label={T.addRow} disabled={spec.categories.length >= maxRows} onclick={addRow} />
      {#if multi}
        <Button icon={Plus} label={T.addSeries} disabled={spec.series.length >= MAX_SERIES} onclick={addSeries} />
        {#if spec.series.length > 1}
          <Button variant="ghost" icon={Trash2} label={T.removeSeries} onclick={() =>
            patch((s) => {
              if (s.chart !== "pie") removeFill(s, s.series.length - 1);
              s.series.pop();
            })} />
        {/if}
      {/if}
      {#if spec.categories.length >= maxRows}<span class="text-base text-ink-muted">{fill(T.maxRows, { n: maxRows })}</span>{/if}
    </div>
  </Group>
{:else if spec.chart === "scatter"}
  <Group legend={T.pointsGroup} problem={has("data") ? (problem?.message ?? null) : null} wide>
    {#each spec.points as q, i (i)}
      <div class="flex items-end gap-3">
        <span class="w-16 pb-2 text-base text-ink-muted">{fill(T.pointN, { n: i + 1 })}</span>
        <NumberField compact label="x" bind:value={() => q[0], (v) => patch((s) => (s.points[i]![0] = v))} />
        <NumberField compact label="y" bind:value={() => q[1], (v) => patch((s) => (s.points[i]![1] = v))} />
        <Button
          variant="ghost"
          icon={Trash2}
          label={T.removePoint}
          disabled={spec.points.length <= 1}
          onclick={() => patch((s) => s.points.splice(i, 1))}
        />
      </div>
    {/each}
    <div>
      <Button
        icon={Plus}
        label={T.addPoint}
        disabled={spec.points.length >= MAX_POINTS}
        onclick={() => patch((s) => s.points.push([...(s.points.at(-1) ?? [0, 0])] as [number, number]))}
      />
    </div>
  </Group>
{:else}
  <Group legend={T.boxGroup} problem={has("data") ? (problem?.message ?? null) : null} wide>
    <SegmentedControl
      label={T.boxGroup}
      options={[
        { value: "raw", label: T.boxFromRaw },
        { value: "summary", label: T.boxFromSummary },
      ]}
      value={fromSummary ? "summary" : "raw"}
      onchange={setBoxMode}
    />
    {#if fromSummary && spec.five_number}
      {@const five = spec.five_number}
      <div class="grid grid-cols-5 gap-3">
        {#each SUMMARY_KEYS as key, k (key)}
          <NumberField
            label={T.summary[key]}
            bind:value={() => five[k] ?? 0, (v) => patch((s) => s.five_number && (s.five_number[k] = v))}
            invalid={has("data")}
          />
        {/each}
      </div>
    {:else}
      <div class="flex flex-col gap-1">
        <label for="raw-{uid}" class="text-base font-semibold text-ink">{T.rawData}</label>
        <textarea
          id="raw-{uid}"
          rows="3"
          value={rawText}
          oninput={(e) => onRaw(e.currentTarget.value)}
          aria-invalid={rawProblem ? true : undefined}
          aria-describedby="raw-{uid}-hint"
          class="w-full rounded-control border bg-paper px-2.5 py-2 text-base text-ink tabular-nums {rawProblem
            ? 'border-danger bg-danger-bg'
            : 'border-line-strong hover:border-ink-muted'}"
        ></textarea>
        <p id="raw-{uid}-hint" class="text-sm {rawProblem ? 'text-danger' : 'text-ink-muted'}">{rawProblem ? T.rawInvalid : T.rawHint}</p>
      </div>
    {/if}
  </Group>
{/if}

{#if spec.chart !== "pie"}
  <Group legend={T.axesGroup} problem={has("axis") ? (problem?.message ?? null) : null}>
    <div class="grid grid-cols-2 gap-3">
      <TextField label={T.xTitle} placeholder={T.xTitlePlaceholder} bind:value={() => spec.x_title, (v) => patch((s) => (s.x_title = v))} />
      <TextField label={T.yTitle} placeholder={T.yTitlePlaceholder} bind:value={() => spec.y_title, (v) => patch((s) => (s.y_title = v))} />
    </div>
    {#each scaleAxes as axis (axis)}
      {@const own = spec[`${axis}_min`] !== undefined}
      <Checkbox label={axis === "y" ? T.ownScale : T.ownScaleX} checked={own} onchange={(on) => setOwnScale(axis, on)} />
      {#if own}
        <div class="grid grid-cols-3 gap-3">
          <NumberField
            label={T.scaleFrom}
            bind:value={() => spec[`${axis}_min`] ?? 0, (v) => patch((s) => (s[`${axis}_min`] = v))}
            invalid={has("axis")}
          />
          <NumberField
            label={T.scaleTo}
            bind:value={() => spec[`${axis}_max`] ?? 10, (v) => patch((s) => (s[`${axis}_max`] = v))}
            invalid={has("axis")}
          />
          <NumberField
            label={T.scaleStep}
            bind:value={() => spec[`${axis}_step`] ?? 1, (v) => patch((s) => (s[`${axis}_step`] = v))}
            invalid={has("axis")}
          />
        </div>
      {/if}
    {/each}
  </Group>
{/if}

<Group legend={T.optionsGroup}>
  {#if spec.chart === "pie"}
    <SegmentedControl
      label={T.pieShow}
      options={(["percent", "angle", "value", "none"] as const).map((v) => ({ value: v, label: T.pieLabels[v] }))}
      value={spec.pie_show}
      onchange={(v: PieLabel) => patch((s) => (s.pie_show = v))}
    />
  {:else}
    {#if cats}
      <Checkbox label={T.valueLabels} checked={spec.value_labels} onchange={(on) => patch((s) => (s.value_labels = on))} />
    {/if}
    <Checkbox label={T.grid} checked={spec.grid} onchange={(on) => patch((s) => (s.grid = on))} />
  {/if}
  {#if spec.chart === "scatter"}
    <Checkbox
      label={T.axesOnly}
      checked={spec.blank === "axes_only"}
      onchange={(on) => patch((s) => (s.blank = on ? "axes_only" : "none"))}
    />
  {:else}
    <label for="chart-blank" class="mt-1 text-base font-semibold text-ink">{T.blankLabel}</label>
    <Select
      id="chart-blank"
      value={spec.blank}
      items={BLANKS.map((b) => ({ value: b, label: (spec.chart === "pie" ? T.pieBlanks : T.blanks)[b] }))}
      onchange={(v) => patch((s) => (s.blank = v as ChartBlank))}
    />
  {/if}
</Group>

{#if fillNames.length > 0}
  <Group legend={T.fillsLabel} hint={T.fillsHint}>
    <div class="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-2">
      {#each fillNames as name, i (i)}
        <label for="fill-{uid}-{i}" class="text-base text-ink">{name}</label>
        <Select
          id="fill-{uid}-{i}"
          label={fill(T.fillOf, { name })}
          value={fillAt(spec, i)}
          items={FILLS.map((f) => ({ value: f, label: T.fills[f] }))}
          onchange={(v) => patch((s) => setFill(s, i, v as Fill))}
        />
      {/each}
    </div>
  </Group>
{/if}
