<!-- The points a curve passes through (left to right), and whether it is smooth or a broken line. -->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { MAX_THROUGH } from "./coordForms";
  import NumberField from "./NumberField.svelte";
  import { fill } from "./num";

  interface Props {
    points: [number, number][];
    smooth: boolean;
    onChange: (points: [number, number][], smooth: boolean) => void;
    invalid?: boolean;
  }

  let { points, smooth, onChange, invalid = false }: Props = $props();

  const T = hu.diagrams.coordinate;

  function set(i: number, axis: 0 | 1, v: number) {
    onChange(
      points.map((q, j) => (j === i ? (axis === 0 ? [v, q[1]] : [q[0], v]) : q)),
      smooth,
    );
  }

  function add() {
    const last = points.at(-1) ?? [0, 0];
    onChange([...points, [last[0] + 1, last[1]]], smooth);
  }
</script>

<div class="flex flex-col gap-3">
  <p class="text-base text-ink-muted">{T.throughHint}</p>
  <ol class="flex flex-col gap-2">
    {#each points as q, i (i)}
      <li class="flex flex-wrap items-end gap-3">
        <span class="w-8 pb-2 text-base text-ink-muted">{i + 1}.</span>
        <NumberField label={T.pointX} class="w-28" {invalid} bind:value={() => q[0], (v) => set(i, 0, v)} />
        <NumberField label={T.pointY} class="w-28" bind:value={() => q[1], (v) => set(i, 1, v)} />
        <Button
          variant="ghost"
          icon={Trash2}
          label={T.removeThroughPoint}
          aria-label={fill(T.removeThroughPointNamed, { n: i + 1 })}
          disabled={points.length <= 2}
          onclick={() =>
            onChange(
              points.filter((_, j) => j !== i),
              smooth,
            )}
        />
      </li>
    {/each}
  </ol>
  <div class="flex flex-wrap items-center gap-x-6 gap-y-2">
    <Button icon={Plus} label={T.addThroughPoint} disabled={points.length >= MAX_THROUGH} onclick={add} />
    <Checkbox label={T.smooth} checked={smooth} onchange={(v) => onChange(points, v)} />
  </div>
</div>
