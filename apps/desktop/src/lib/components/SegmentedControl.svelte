<!--
  Segmented control (ADR-013): one choice out of a few, 4 px radius, never pills. Arrow keys move the choice
  (radio group pattern). Every option has a Hungarian text label.
-->
<script lang="ts" generics="T extends string">
  interface Option {
    value: T;
    label: string;
    title?: string;
  }

  interface Props {
    options: Option[];
    value: T;
    /** Accessible name of the group. */
    label: string;
    onchange: (value: T) => void;
    /** Stretch the segments to the full width. */
    fill?: boolean;
  }

  let { options, value, label, onchange, fill = false }: Props = $props();
  let buttons: HTMLButtonElement[] = $state([]);

  function onKeyDown(e: KeyboardEvent, i: number) {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = (i + step + options.length) % options.length;
    onchange(options[next]!.value);
    buttons[next]?.focus();
  }
</script>

<div role="radiogroup" aria-label={label} class="inline-flex rounded-control border border-line-strong bg-paper p-0.5" class:flex={fill} class:w-full={fill}>
  {#each options as opt, i (opt.value)}
    {@const on = opt.value === value}
    <button
      bind:this={buttons[i]}
      type="button"
      role="radio"
      aria-checked={on}
      tabindex={on || (i === 0 && !options.some((o) => o.value === value)) ? 0 : -1}
      title={opt.title}
      class="h-8 rounded-control px-3.5 text-base whitespace-nowrap transition-colors {on
        ? 'bg-primary font-semibold text-on-primary'
        : 'text-ink hover:bg-archive'}"
      class:flex-1={fill}
      onclick={() => onchange(opt.value)}
      onkeydown={(e) => onKeyDown(e, i)}
    >
      {opt.label}
    </button>
  {/each}
</div>
