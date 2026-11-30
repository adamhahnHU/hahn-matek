<!--
  A small visual formula field for the answer-space table (header, values, row name). The teacher types numbers or
  expressions; the stored text is the normalized form from the backend normalizer (never shown as source, INV-01).
-->
<script lang="ts">
  import { onMount } from "svelte";

  import { api } from "../../api/commands";
  import { createField, setupField } from "../math/mathlive";

  interface Props {
    value: string;
    label: string;
    onchange: (latex: string) => void;
    /** CSS width of the field. */
    width?: string;
  }

  let { value, label, onchange, width = "3.6em" }: Props = $props();

  let host: HTMLSpanElement | undefined = $state();
  let field: ReturnType<typeof createField> | null = null;
  let lastCommitted = "";

  async function commit(): Promise<void> {
    if (!field) return;
    const raw = field.value;
    let latex = raw;
    if (raw.trim() !== "") {
      try {
        latex = (await api.normalizeMath(raw)).latex;
      } catch {
        latex = raw;
      }
    }
    if (latex !== lastCommitted) {
      lastCommitted = latex;
      onchange(latex);
    }
  }

  onMount(() => {
    if (!host) return;
    const mf = createField();
    field = mf;
    lastCommitted = value;
    mf.value = value;
    mf.setAttribute("aria-label", label);
    mf.classList.add("hm-answer-mf");
    mf.style.width = width;
    // eslint-disable-next-line svelte/no-dom-manipulating -- the MathLive element is created imperatively (ADR-003)
    host.appendChild(mf);
    const cleanup = setupField(mf, { onEscape: () => mf.blur(), onLeave: () => {} });
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter") {
        e.preventDefault();
        mf.blur();
      }
    };
    mf.addEventListener("change", commit);
    mf.addEventListener("focusout", commit);
    mf.addEventListener("keydown", onKey);
    return () => {
      mf.removeEventListener("change", commit);
      mf.removeEventListener("focusout", commit);
      mf.removeEventListener("keydown", onKey);
      cleanup();
      mf.remove();
      field = null;
    };
  });

  // The value changed from outside (e.g. the column count): show it unless the teacher is typing here.
  $effect(() => {
    const v = value;
    if (field && v !== lastCommitted && !field.hasFocus()) {
      field.value = v;
      lastCommitted = v;
    }
  });
</script>

<span bind:this={host} class="inline-flex"></span>

<style>
  :global(math-field.hm-answer-mf) {
    display: inline-block;
    font-size: 17px;
    min-height: 2rem;
    padding: 1px 6px;
    border: 1px solid var(--color-line-strong);
    border-radius: var(--radius-control);
    background: var(--color-paper);
    color: var(--color-ink);
  }
  :global(math-field.hm-answer-mf:focus-within) {
    outline: 2px solid var(--color-focus);
    outline-offset: 1px;
  }
</style>
