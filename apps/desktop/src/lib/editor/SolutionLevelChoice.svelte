<!--
  „Megoldás készítése” level choice (ADR-032): megoldókulcs, érettségi-style javítási útmutató or a step-by-step
  solution. Shown inline where the teacher clicked; opens on the level picked last time. Esc or Mégse closes it.
-->
<script lang="ts">
  import BookCheck from "@lucide/svelte/icons/book-check";
  import ListChecks from "@lucide/svelte/icons/list-checks";
  import ListOrdered from "@lucide/svelte/icons/list-ordered";

  import type { SolutionLevel } from "../bindings/SolutionLevel";
  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";

  interface Props {
    /** The level the choice opens on (focused and marked). */
    current: SolutionLevel;
    /** How many tasks the choice applies to (shown in the question when more than one). */
    count?: number;
    onpick: (level: SolutionLevel) => void;
    oncancel: () => void;
  }

  let { current, count = 1, onpick, oncancel }: Props = $props();
  const s = hu.editor.solutions.levels;
  const options = [
    { level: "brief", icon: ListChecks, ...s.brief },
    { level: "grading", icon: BookCheck, ...s.grading },
    { level: "detailed", icon: ListOrdered, ...s.detailed },
  ] as const;

  function focusCurrent(node: HTMLButtonElement, on: boolean): void {
    if (on) node.focus();
  }
</script>

<!-- The wrapper only catches Esc from the buttons inside; the group is the labelled control. -->
<div class="w-full" role="presentation" onkeydown={(e) => e.key === "Escape" && oncancel()}>
  <div
    class="flex w-full flex-col gap-2.5 rounded-control border border-line-strong bg-paper p-3"
    role="group"
    aria-label={s.question(count)}
  >
    <p class="text-base font-semibold text-ink">{s.question(count)}</p>
    <div class="grid gap-2 sm:grid-cols-3">
      {#each options as o (o.level)}
        {@const on = o.level === current}
        <button
          type="button"
          use:focusCurrent={on}
          class="flex items-start gap-2.5 rounded-control border px-3 py-2.5 text-left transition-colors hover:bg-primary-subtle {on
            ? 'border-primary'
            : 'border-line'}"
          aria-describedby="hm-level-{o.level}"
          onclick={() => onpick(o.level)}
        >
          <o.icon size={18} class="mt-0.5 shrink-0 {on ? 'text-primary' : 'text-ink-muted'}" aria-hidden="true" />
          <span class="flex flex-col gap-0.5">
            <span class="text-base font-semibold text-ink">{o.label}</span>
            <span id="hm-level-{o.level}" class="text-sm text-ink-muted">{o.hint}</span>
          </span>
        </button>
      {/each}
    </div>
    <div class="flex">
      <Button variant="ghost" label={hu.actions.cancel} onclick={oncancel} />
    </div>
  </div>
</div>
