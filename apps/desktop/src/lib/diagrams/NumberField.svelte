<!--
  Number input that speaks Hungarian: accepts `2,5`, `−3` (and `2π` when `pi`), shows values with a decimal comma.
  While the text is unreadable the last good value stays in effect and a gentle hint appears; arrow keys step.
-->
<script lang="ts">
  import { untrack } from "svelte";

  import { hu } from "../i18n/hu";
  import { fill, formatHu, parseHu } from "./num";

  interface Props {
    label: string;
    value: number;
    pi?: boolean;
    min?: number;
    max?: number;
    integer?: boolean;
    step?: number;
    /** Highlight as part of a renderer refusal. */
    invalid?: boolean;
    hint?: string | undefined;
    /** Visually compact (narrow) variant for rows. */
    compact?: boolean;
    class?: string;
  }

  let {
    label,
    value = $bindable(),
    pi = false,
    min,
    max,
    integer = false,
    step = 1,
    invalid = false,
    hint,
    compact = false,
    class: cls = "",
  }: Props = $props();

  const uid = $props.id();
  const T = hu.diagrams.number;
  let text = $state(untrack(() => formatHu(value, { pi })));
  let problem: string | null = $state(null);

  // Follow outside changes (preset buttons, template switches) without fighting the teacher's typing.
  $effect(() => {
    const v = value;
    untrack(() => {
      if (parseHu(text, { pi }) !== v) {
        text = formatHu(v, { pi });
        problem = null;
      }
    });
  });

  function check(n: number | null): string | null {
    if (n === null) return pi ? T.invalidPi : T.invalid;
    if (integer && !Number.isInteger(n)) return T.integer;
    if (min !== undefined && n < min) return fill(T.tooSmall, { min: formatHu(min) });
    if (max !== undefined && n > max) return fill(T.tooLarge, { max: formatHu(max) });
    return null;
  }

  function oninput(e: Event & { currentTarget: HTMLInputElement }) {
    text = e.currentTarget.value;
    const n = parseHu(text, { pi });
    problem = text.trim() === "" ? null : check(n);
    if (n !== null && !problem) value = n;
  }

  function onblur() {
    if (!problem && text.trim() !== "") text = formatHu(value, { pi });
    if (text.trim() === "") text = formatHu(value, { pi });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    let next = Math.round(((value + (e.key === "ArrowUp" ? step : -step)) / step) * 1e9) / 1e9;
    if (min !== undefined) next = Math.max(min, next);
    if (max !== undefined) next = Math.min(max, next);
    value = next;
    text = formatHu(next, { pi });
    problem = null;
  }
</script>

<div class="flex min-w-0 flex-col gap-1 {cls}">
  <label for="nf-{uid}" class="text-base font-semibold text-ink">{label}</label>
  <input
    id="nf-{uid}"
    type="text"
    inputmode="decimal"
    autocomplete="off"
    spellcheck="false"
    value={text}
    {oninput}
    {onblur}
    {onkeydown}
    aria-invalid={problem || invalid ? true : undefined}
    aria-describedby={problem || hint ? `nf-${uid}-hint` : undefined}
    class="h-9 w-full min-w-0 rounded-control border bg-paper px-2.5 text-base text-ink tabular-nums {problem || invalid
      ? 'border-danger bg-danger-bg'
      : 'border-line-strong hover:border-ink-muted'} {compact ? 'max-w-28' : ''}"
  />
  {#if problem}
    <p id="nf-{uid}-hint" class="text-sm text-danger" role="status">{problem}</p>
  {:else if hint}
    <p id="nf-{uid}-hint" class="text-sm text-ink-muted">{hint}</p>
  {/if}
</div>
