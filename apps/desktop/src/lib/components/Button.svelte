<!--
  Desktop button (ADR-013). A Hungarian `label` is mandatory: icon-only buttons are not possible (SPEC §7.2).
-->
<script lang="ts">
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import type { Component } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Variant = "primary" | "secondary" | "ghost" | "danger";

  interface Props extends Omit<HTMLButtonAttributes, "children"> {
    label: string;
    icon?: Component<{ size?: number; class?: string; "aria-hidden"?: boolean }>;
    /** Shows a spinning loader icon instead of `icon` (also spins automatically when `icon={LoaderCircle}`). */
    loading?: boolean;
    variant?: Variant;
  }

  let { label, icon: Icon, loading = false, variant = "secondary", type = "button", ...rest }: Props = $props();

  const spinning = $derived(loading || Icon === LoaderCircle);

  const variants: Record<Variant, string> = {
    primary:
      "h-9 bg-primary text-on-primary border-primary hover:bg-primary-hover active:bg-primary-active font-semibold",
    secondary: "h-8 bg-paper text-ink border-line-strong hover:bg-archive active:bg-desk",
    ghost: "h-8 bg-transparent text-ink border-transparent hover:bg-desk",
    danger: "h-8 bg-paper text-danger border-danger hover:bg-danger-bg",
  };
</script>

<button
  {type}
  class="inline-flex items-center gap-2 rounded-control border px-3 text-base whitespace-nowrap transition-colors disabled:opacity-50 {variants[
    variant
  ]}"
  {...rest}
>
  {#if spinning}
    <LoaderCircle size={16} class="hm-spin shrink-0" aria-hidden={true} />
  {:else if Icon}
    <Icon size={16} aria-hidden={true} />
  {/if}
  <span>{label}</span>
</button>
