<!-- "Tanulói kitöltésre": the values of the figure that stay empty on the printed sheet (the student fills them in). -->
<script lang="ts">
  import type { DiagramSpec } from "../bindings/DiagramSpec";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { blankChoices, blanksOf, pruneBlanks, setBlanks, toggleBlank } from "./blanks";
  import Group from "./Group.svelte";

  let { spec }: { spec: DiagramSpec } = $props();

  const b = hu.editor.blanks;
  const choices = $derived(blankChoices(spec));
  const marked = $derived(blanksOf(spec));
  const GROUPS = ["sides", "angles", "points"] as const;
  const groupTitle = { sides: b.sides, angles: b.angles, points: b.points };

  // The master switch is on while at least one value is marked, or while the teacher is still choosing.
  let choosing = $state(false);
  const on = $derived(choosing || marked.length > 0);

  function setOn(v: boolean): void {
    choosing = v;
    setBlanks(spec, v ? (marked.length ? marked : choices.map((c) => c.key)) : []);
  }

  // A cleared label removes its mark.
  $effect(() => {
    const kept = pruneBlanks(spec);
    if (kept.length !== marked.length) setBlanks(spec, kept);
  });
</script>

{#if choices.length}
  <Group legend={b.group} hint={on ? b.hint : undefined}>
    <Checkbox label={b.all} checked={on} onchange={setOn} />
    {#if on}
      {#each GROUPS as g (g)}
        {@const list = choices.filter((c) => c.group === g)}
        {#if list.length}
          <div class="flex flex-wrap items-center gap-x-5 gap-y-1.5 pl-7">
            <span class="text-base font-semibold text-ink">{groupTitle[g]}</span>
            {#each list as c (c.key)}
              <Checkbox label={c.label} checked={marked.includes(c.key)} onchange={(v) => setBlanks(spec, toggleBlank(marked, c.key, v, choices))} />
            {/each}
          </div>
        {/if}
      {/each}
    {/if}
  </Group>
{/if}
