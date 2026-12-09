<!--
  Builder E: number line with up to 4 interval rows, single marked points and an axis-only student variant. Endpoint style is an explicit choice (● zárt / ○ nyílt); the caption
  follows the endpoints (`−2 ≤ x < 5`) until the teacher edits it.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import Plus from "@lucide/svelte/icons/plus";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import type { Endpoint } from "../bindings/Endpoint";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import Group from "./Group.svelte";
  import StudentBlanks from "./StudentBlanks.svelte";
  import NumberField from "./NumberField.svelte";
  import { nextInterval, setBounded, suggestCaption, type SpecOf } from "./model";
  import { fill } from "./num";
  import type { Problem } from "./problems";

  let { spec = $bindable(), problem }: { spec: SpecOf<"number_line">; problem: Problem | null } = $props();

  const T = hu.diagrams.numberLine;
  const has = (f: string) => problem?.fields.includes(f) ?? false;

  /** Per interval: has the teacher written their own caption? (Then we stop auto-updating it.) */
  let custom: boolean[] = $state(untrack(() => spec.intervals.map((iv) => iv.label !== suggestCaption(iv))));
  /** Last endpoint per side, restored when "nem korlátos" is switched off again. */
  const memory: { from: Endpoint | null; to: Endpoint | null }[] = [];

  $effect(() => {
    spec.intervals.forEach((iv, i) => {
      const suggestion = suggestCaption(iv);
      if (!untrack(() => custom[i]) && iv.label !== suggestion) iv.label = suggestion;
    });
  });

  const styles = [
    { value: "closed", label: T.closed },
    { value: "open", label: T.open },
  ];

  function toggleBounded(i: number, side: "from" | "to", unbounded: boolean) {
    const iv = spec.intervals[i];
    if (!iv) return;
    const mem = (memory[i] ??= { from: null, to: null });
    if (unbounded) mem[side] = iv[side];
    spec.intervals[i] = setBounded(iv, side, !unbounded, mem[side]);
  }

  function add() {
    spec.intervals.push(nextInterval(spec.intervals, spec.min, spec.max));
    custom.push(false);
  }

  const MAX_INTERVALS = 4;
  const MAX_POINTS = 12;

  function addPoint() {
    const taken = new Set((spec.points ?? []).map((q) => q.value));
    const step = Number.isFinite(spec.step) && spec.step > 0 ? spec.step : 1;
    let value = Math.round((spec.min + spec.max) / 2 / step) * step;
    if (!Number.isFinite(value)) value = 0;
    while (taken.has(value) && value < spec.max) value += step;
    spec.points = [...(spec.points ?? []), { value, closed: true, label: "" }];
  }

  function removePoint(i: number) {
    const next = (spec.points ?? []).filter((_, k) => k !== i);
    if (next.length) spec.points = next;
    else delete spec.points;
  }

  function setAxisOnly(on: boolean) {
    if (on) spec.blank = "axis_only";
    else delete spec.blank;
  }

  function remove(i: number) {
    spec.intervals.splice(i, 1);
    custom.splice(i, 1);
    memory.splice(i, 1);
  }
</script>

<Group legend={T.axisGroup} problem={has("axis") ? (problem?.message ?? null) : null}>
  <div class="grid grid-cols-3 gap-3">
    <NumberField label={T.min} bind:value={spec.min} invalid={has("axis")} />
    <NumberField label={T.max} bind:value={spec.max} invalid={has("axis")} />
    <NumberField label={T.step} bind:value={spec.step} invalid={has("axis")} step={0.5} />
  </div>
  <NumberField label={T.labelEvery} bind:value={spec.label_every} integer min={1} max={50} class="max-w-md" />
</Group>

<Group legend={T.intervalsGroup} wide>
  {#each spec.intervals as iv, i (i)}
    {@const bad = has(`interval${i}`)}
    <div class="flex flex-col gap-3 rounded-card border bg-paper p-3 {bad ? 'border-danger' : 'border-line'}">
      <div class="flex items-center justify-between gap-3">
        <span class="text-base font-bold text-ink">{fill(T.intervalTitle, { n: i + 1 })}</span>
        <Button variant="ghost" icon={Trash2} label={T.removeInterval} aria-label={fill(T.removeIntervalNamed, { n: i + 1 })} onclick={() => remove(i)} />
      </div>
      <div class="grid grid-cols-1 gap-4 wide:grid-cols-2">
        {#each [{ side: "from" as const, title: T.leftEnd, unb: T.leftUnbounded }, { side: "to" as const, title: T.rightEnd, unb: T.rightUnbounded }] as e (e.side)}
          {@const ep = iv[e.side]}
          <div class="flex flex-col gap-2">
            <span class="text-base font-semibold text-ink">{e.title}</span>
            <Checkbox label={e.unb} checked={ep === null} onchange={(v) => toggleBounded(i, e.side, v)} />
            {#if ep}
              <div class="flex flex-wrap items-end gap-3">
                <NumberField label={T.value} bind:value={ep.value} invalid={bad} class="w-28" step={0.5} />
                <div class="flex flex-col gap-1">
                  <span class="text-base font-semibold text-ink">{T.endpointStyle}</span>
                  <SegmentedControl
                    label={T.endpointStyle}
                    options={styles}
                    value={ep.closed ? "closed" : "open"}
                    onchange={(v) => (ep.closed = v === "closed")}
                  />
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>
      {#if bad}<p role="alert" class="text-base text-danger">{problem?.message}</p>{/if}
      <div class="flex flex-wrap items-end gap-3">
        <TextField
          label={T.caption}
          bind:value={() => iv.label, (v) => {
            iv.label = v;
            custom[i] = v !== suggestCaption(iv);
          }}
          maxlength={40}
          class="min-w-56 flex-1"
        />
        <Button
          icon={RotateCcw}
          label={T.suggest}
          title={fill(T.suggestTitle, { caption: suggestCaption(iv) })}
          disabled={!custom[i]}
          onclick={() => {
            custom[i] = false;
            iv.label = suggestCaption(iv);
          }}
        />
      </div>
    </div>
  {/each}
  <div class="flex items-center gap-3">
    <Button icon={Plus} label={T.addInterval} disabled={spec.intervals.length >= MAX_INTERVALS} onclick={add} />
    {#if spec.intervals.length >= MAX_INTERVALS}<span class="text-base text-ink-muted">{T.maxIntervals}</span>{/if}
  </div>
</Group>

<Group legend={T.pointsGroup} hint={T.pointsHint} wide problem={has("points") ? (problem?.message ?? null) : null}>
  {#each spec.points ?? [] as q, i (i)}
    <div class="flex flex-col gap-3 rounded-card border border-line bg-paper p-3">
      <div class="flex items-center justify-between gap-3">
        <span class="text-base font-bold text-ink">{fill(T.pointTitle, { n: i + 1 })}</span>
        <Button variant="ghost" icon={Trash2} label={T.removePoint} aria-label={fill(T.removePointNamed, { n: i + 1 })} onclick={() => removePoint(i)} />
      </div>
      <div class="flex flex-wrap items-end gap-3">
        <NumberField label={T.value} bind:value={q.value} class="w-28" step={0.5} />
        <div class="flex flex-col gap-1">
          <span class="text-base font-semibold text-ink">{T.pointStyle}</span>
          <SegmentedControl label={T.pointStyle} options={styles} value={q.closed ? "closed" : "open"} onchange={(v) => (q.closed = v === "closed")} />
        </div>
        <TextField label={T.pointLabel} bind:value={() => q.label ?? "", (v) => (q.label = v)} maxlength={12} class="min-w-40 flex-1" />
      </div>
    </div>
  {/each}
  <div class="flex items-center gap-3">
    <Button icon={Plus} label={T.addPoint} disabled={(spec.points?.length ?? 0) >= MAX_POINTS} onclick={addPoint} />
    {#if (spec.points?.length ?? 0) >= MAX_POINTS}<span class="text-base text-ink-muted">{T.maxPoints}</span>{/if}
  </div>
</Group>

<Group legend={T.blankGroup} hint={spec.blank === "axis_only" ? T.axisOnlyHint : undefined}>
  <Checkbox label={T.axisOnly} checked={spec.blank === "axis_only"} onchange={setAxisOnly} />
</Group>

<StudentBlanks {spec} />
