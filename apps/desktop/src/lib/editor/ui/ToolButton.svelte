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
    variant?: "plain" | "primary" | "danger";
    onclick: () => void;
  }

  let { label, icon: Icon, title, pressed = undefined, disabled = false, variant = "plain", onclick }: Props = $props();
</script>

<button
  type="button"
  class="inline-flex h-8 items-center gap-1 rounded-control border px-2 text-sm font-medium whitespace-nowrap transition-colors disabled:opacity-45 {variant ===
  'primary'
    ? 'border-primary bg-primary font-semibold text-on-primary hover:bg-primary-hover'
    : variant === 'danger'
      ? 'border-transparent text-danger hover:border-danger/30 hover:bg-danger/10'
      : pressed
        ? 'border-primary bg-primary-subtle font-semibold text-primary'
        : 'border-transparent text-ink hover:border-line hover:bg-archive'}"
  aria-pressed={pressed}
  {title}
  {disabled}
  onmousedown={(e) => e.preventDefault()}
  {onclick}
>
  {#if Icon}<Icon size={15} aria-hidden={true} />{/if}
  <span>{label}</span>
</button>
