<!-- Mini picture of an answer space kind (decorative: the tile always carries its Hungarian text label). -->
<script lang="ts">
  import type { AnswerKind } from "../answer-space";

  let { kind, small = false }: { kind: AnswerKind; small?: boolean } = $props();
</script>

<svg viewBox="0 0 44 30" width={small ? 33 : 44} height={small ? 22.5 : 30} aria-hidden="true" class="shrink-0 text-ink-muted" fill="none" stroke="currentColor" stroke-width="1.2">
  <rect x="0.6" y="0.6" width="42.8" height="28.8" rx="2" stroke="var(--color-line-strong)" />
  {#if kind === "none"}
    <path d="M12 21 L32 9" stroke="var(--color-line-strong)" />
  {:else if kind === "lines"}
    <path d="M6 9H38M6 15H38M6 21H38" stroke-dasharray="1.2 2.2" stroke-linecap="round" />
  {:else if kind === "grid"}
    <path d="M6 6V24M12 6V24M18 6V24M24 6V24M30 6V24M36 6V24M6 6H36M6 12H36M6 18H36M6 24H36" stroke="var(--color-line-strong)" stroke-width="0.8" />
  {:else if kind === "blank"}
    <rect x="7" y="6" width="30" height="18" stroke-dasharray="3 2.5" />
  {:else if kind === "coordinate"}
    <path d="M6 15H38M22 5V25" />
    <path d="M35 12.5L38 15L35 17.5M19.5 8L22 5L24.5 8" stroke-linejoin="round" />
    <path d="M14 14V16M30 14V16M21 10H23M21 20H23" stroke-width="0.9" />
  {:else if kind === "value_table"}
    <rect x="6" y="8" width="32" height="14" />
    <path d="M6 15H38M14 8V22M22 8V22M30 8V22" />
  {:else if kind === "figure"}
    <circle cx="18" cy="15" r="7.5" />
    <circle cx="26" cy="15" r="7.5" />
  {:else if kind === "table"}
    <rect x="6" y="6" width="32" height="18" />
    <path d="M6 12H38M6 18H38M14 6V24M22 6V24M30 6V24" />
    <path d="M23 13.5L29 16.5M31 19.5L37 22.5" stroke-width="0.8" stroke="var(--color-line-strong)" />
  {:else if kind === "box_plot_template"}
    <path d="M6 22H38M8 20.5V23.5M15 20.5V23.5M22 20.5V23.5M29 20.5V23.5M36 20.5V23.5" stroke-width="0.9" />
    <path d="M9 11H14M30 11H35M9 8V14M35 8V14" />
    <rect x="14" y="7" width="16" height="8" />
    <path d="M21 7V15" />
  {:else if kind === "choice"}
    <path d="M6 16H24" stroke-dasharray="1.2 2.2" stroke-linecap="round" />
    <rect x="28" y="9" width="10" height="12" />
  {:else if kind === "true_false"}
    <g font-size="7" font-family="var(--font-paper)" fill="currentColor" stroke="none">
      <text x="8" y="13">I</text><text x="8" y="23">H</text>
      <text x="18" y="13">I</text><text x="18" y="23">H</text>
      <text x="28" y="13">I</text><text x="28" y="23">H</text>
    </g>
    <circle cx="9.3" cy="10.6" r="3.4" stroke-width="0.9" />
    <circle cx="20" cy="20.6" r="3.6" stroke-width="0.9" />
  {:else}
    <path d="M6 21H38" stroke-dasharray="1.2 2.2" stroke-linecap="round" />
    <path d="M7 14H15" stroke-width="1.6" stroke-linecap="round" />
  {/if}
</svg>
