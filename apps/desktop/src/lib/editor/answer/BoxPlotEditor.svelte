<!--
  Doboz-ábra sablon (ADR-027): the axis (start, end, tick step) and, optionally, the five values of the key
  (minimum, alsó kvartilis, medián, felső kvartilis, maximum). A key is stored only when all five are given, in order
  and on the axis; otherwise a calm hint says what is missing.
-->
<script lang="ts">
  import { untrack } from "svelte";

  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import TextField from "../../components/TextField.svelte";
  import NumberField from "../../diagrams/NumberField.svelte";
  import { formatHu, parseHu } from "../../diagrams/num";
  import { hu } from "../../i18n/hu";
  import { boxAxisProblem, boxKeyFrom } from "../answer-space";

  type Box = Extract<AnswerSpace, { kind: "box_plot_template" }>;

  let { space, onchange }: { space: Box; onchange: (space: Box) => void } = $props();
  const a = hu.editor.answer;

  let axis = $state(untrack(() => ({ min: space.min, max: space.max, step: space.step })));
  let texts: string[] = $state(untrack(() => (space.key ?? [null, null, null, null, null]).map((v) => (v === null ? "" : formatHu(v)))));

  const axisProblem = $derived(boxAxisProblem(axis.min, axis.max, axis.step));
  const keyRead = $derived(boxKeyFrom(texts.map((t) => parseHu(t)), { ...space, ...axis }));
  const unreadable = $derived(texts.some((t) => t.trim() !== "" && parseHu(t) === null));

  function setAxis(part: "min" | "max" | "step", v: number): void {
    axis = { ...axis, [part]: v };
    if (!boxAxisProblem(axis.min, axis.max, axis.step)) {
      const read = boxKeyFrom(texts.map((t) => parseHu(t)), { ...space, ...axis });
      onchange({ ...space, ...axis, key: read.key });
    }
  }

  function setKeyText(i: number, v: string): void {
    texts[i] = v;
    const read = boxKeyFrom(texts.map((t) => parseHu(t)), { ...space, ...axis });
    onchange({ ...space, key: read.key });
  }
</script>

<div class="flex flex-col gap-2.5">
  <div class="flex flex-col gap-1.5">
    <span class="text-base font-semibold">{a.boxAxis}</span>
    <div class="grid grid-cols-3 gap-2.5">
      <NumberField label={a.boxMin} bind:value={() => axis.min, (v) => setAxis("min", v)} />
      <NumberField label={a.boxMax} bind:value={() => axis.max, (v) => setAxis("max", v)} />
      <NumberField label={a.boxStep} min={0} bind:value={() => axis.step, (v) => setAxis("step", v)} />
    </div>
    {#if axisProblem}
      <p class="text-sm text-ink-muted" role="status">{axisProblem === "order" ? a.boxAxisOrder : axisProblem === "step" ? a.boxAxisStep : a.boxAxisTicks}</p>
    {/if}
  </div>
  <div class="flex flex-col gap-1.5">
    <span class="text-base font-semibold">{a.boxKey}</span>
    <div class="grid grid-cols-5 gap-2">
      {#each a.boxFields as name, i (name)}
        <TextField label={name} inputmode="decimal" maxlength={12} bind:value={() => texts[i] ?? "", (v) => setKeyText(i, v)} />
      {/each}
    </div>
    {#if unreadable}
      <p class="text-sm text-ink-muted" role="status">{hu.diagrams.number.invalid}</p>
    {:else if keyRead.problem}
      <p class="text-sm text-ink-muted" role="status">{keyRead.problem === "incomplete" ? a.boxKeyIncomplete : keyRead.problem === "order" ? a.boxKeyOrder : a.boxKeyRange}</p>
    {/if}
  </div>
</div>
