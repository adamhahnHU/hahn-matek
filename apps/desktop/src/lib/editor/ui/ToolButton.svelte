<!--
  Toolbar toggle/command button for the editing ribbon: Lucide icon + Hungarian label, optional pressed state.
  It never steals focus from the text or the open formula (mousedown is cancelled), like Word's ribbon.
-->
<script lang="ts">
  import type { Component } from "svelte";

  interface Props {
    label: string;
    icon?: Component<{ size?: number; "aria-hidden"?: boolean }>;
    title?: string;
    pressed?: boolean | undefined;
    disabled?: boolean;
    variant?: "plain" | "primary";
    onclick: () => void;
  }

  let { label, icon: Icon, title, pressed = undefined, disabled = false, variant = "plain", onclick }: Props = $props();
</script>

<button
  type="button"
  class="inline-flex h-10 min-w-10 items-center gap-1.5 rounded-control border px-2.5 text-base whitespace-nowrap transition-colors disabled:opacity-45 {variant ===
  'primary'
    ? 'border-primary bg-primary font-semibold text-on-primary hover:bg-primary-hover'
    : pressed
      ? 'border-primary bg-primary-subtle text-primary'
      : 'border-transparent text-ink hover:border-line hover:bg-archive'}"
  aria-pressed={pressed}
  {title}
  {disabled}
  onmousedown={(e) => e.preventDefault()}
  {onclick}
>
  {#if Icon}<Icon size={17} aria-hidden={true} />{/if}
  <span>{label}</span>
</button>
