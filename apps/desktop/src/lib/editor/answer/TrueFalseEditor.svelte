<!-- Igaz/Hamis (ADR-027): number of statements (A, B, C …) and, optionally, the key: I or H per statement. -->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import Button from "../../components/Button.svelte";
  import SegmentedControl from "../../components/SegmentedControl.svelte";
  import { hu } from "../../i18n/hu";
  import { MAX_STATEMENTS, MIN_STATEMENTS, setStatement, statementLetter, stepStatements } from "../answer-space";
  import Stepper from "./Stepper.svelte";

  type TrueFalse = Extract<AnswerSpace, { kind: "true_false" }>;

  let { space, onchange }: { space: TrueFalse; onchange: (space: TrueFalse) => void } = $props();
  const a = hu.editor.answer;

  const options = [
    { value: "i", label: a.trueShort, title: a.trueLong },
    { value: "h", label: a.falseShort, title: a.falseLong },
  ];
</script>

<div class="flex flex-col gap-2.5">
  <div class="flex items-center justify-between gap-3">
    <span class="text-base font-semibold">{a.statementsCount}</span>
    <Stepper
      value={space.count}
      text={a.statements(space.count)}
      lessLabel={a.fewer}
      moreLabel={a.more}
      min={MIN_STATEMENTS}
      max={MAX_STATEMENTS}
      onstep={(d) => onchange(stepStatements(space, d))}
    />
  </div>
  <div class="flex flex-col gap-1.5">
    <div class="flex items-center justify-between gap-3">
      <span class="text-base font-semibold">{a.statementKey}</span>
      {#if space.key}<Button variant="ghost" label={a.clearKey} title={a.clearKeyTitle} onclick={() => onchange({ ...space, key: null })} />{/if}
    </div>
    <div class="grid grid-cols-2 gap-x-4 gap-y-1.5">
      {#each Array.from({ length: space.count }, (_, i) => i) as i (i)}
        {@const v = space.key ? (space.key[i] === false ? "h" : "i") : ""}
        <div class="flex items-center gap-2">
          <span class="w-6 text-base font-semibold">{statementLetter(i)}</span>
          <SegmentedControl label={a.statementRow(statementLetter(i))} {options} value={v} onchange={(x) => onchange(setStatement(space, i, x === "i"))} />
          {#if !space.key}<span class="text-sm text-ink-muted">{a.keyNotGiven}</span>{/if}
        </div>
      {/each}
    </div>
    {#if !space.key}<p class="text-sm text-ink-muted">{a.trueFalseHint}</p>{/if}
  </div>
</div>
