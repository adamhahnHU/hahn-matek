<!--
  One cell of the value-table editor. Shows the value as rendered math (like on the printed page); a click or Tab
  turns it into a plain text field (`-2`, `1/2`, `√2`, `π`, `f(x)`). Enter / leaving the cell hands the typed text to
  the math normalizer of the app (never converted here), Escape cancels.
-->
<script lang="ts">
  import { api } from "../../api/commands";
  import { mathMarkup } from "../../doc/math";

  interface Props {
    /** Canonical math of the cell. */
    value: string;
    label: string;
    onchange: (latex: string) => void;
    class?: string;
  }

  let { value, label, onchange, class: cls = "" }: Props = $props();

  let editing = $state(false);
  let text = $state("");
  let input: HTMLInputElement | undefined = $state();
  let cancelled = false;

  const markup = $derived(mathMarkup(value, false));

  async function start(): Promise<void> {
    if (editing) return;
    cancelled = false;
    try {
      text = value === "" ? "" : await api.mathPlainText(value);
    } catch {
      text = value;
    }
    editing = true;
    queueMicrotask(() => {
      input?.focus();
      input?.select();
    });
  }

  async function finish(): Promise<void> {
    if (!editing) return;
    editing = false;
    if (cancelled) return;
    const typed = text.trim();
    if (typed === "") {
      if (value !== "") onchange("");
      return;
    }
    try {
      const latex = await api.mathFromPlain(typed);
      if (latex !== value) onchange(latex);
    } catch {
      /* the value stays as it was */
    }
  }

  function onKey(e: KeyboardEvent): void {
    if (e.key === "Enter") {
      e.preventDefault();
      void finish();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      cancelled = true;
      editing = false;
    }
  }
</script>

{#if editing}
  <input
    bind:this={input}
    bind:value={text}
    type="text"
    autocomplete="off"
    spellcheck="false"
    aria-label={label}
    class="h-10 w-full min-w-0 rounded-control border border-primary bg-paper px-1.5 text-center font-paper text-base text-ink {cls}"
    onkeydown={onKey}
    onblur={() => void finish()}
  />
{:else}
  <button
    type="button"
    aria-label={label}
    title={label}
    class="flex h-10 w-full min-w-0 items-center justify-center rounded-control border border-transparent px-1.5 font-paper text-math text-ink hover:border-line-strong hover:bg-primary-subtle focus-visible:border-primary {cls}"
    onfocus={() => void start()}
    onclick={() => void start()}
  >
    {#if markup}
      <!-- eslint-disable-next-line svelte/no-at-html-tags -- MathLive markup generated locally from normalized math, never user HTML -->
      {@html markup}
    {:else}
      <span class="text-sm text-ink-muted italic">&nbsp;&nbsp;&nbsp;&nbsp;</span>
    {/if}
  </button>
{/if}
