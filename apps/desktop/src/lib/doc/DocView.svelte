<!--
  Read-only renderer for a content document (Tiptap JSON, ADR-015) with static math (MathLive markup, never raw
  LaTeX — INV-01) and figures. Used by bank cards, the expanded card, the sheet preview and solutions.
  CONTRACT PLACEHOLDER — owned by the bank workstream (props are the contract).
-->
<script lang="ts">
  import type { Figure } from "../bindings/Figure";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";

  interface Props {
    doc: JsonValue | null;
    /** Figures referenced by `figure` nodes (`attrs.ref`). */
    figures?: Figure[];
    /** Clamp to N lines (cards); 0 = no clamp. */
    clamp?: number;
    /** `card`: UI font 16px; `paper`: serif paper font 17–18px (sheet preview / print parity). */
    variant?: "card" | "paper";
    /** Hide figures (compact card rows). */
    hideFigures?: boolean;
  }

  let { doc, figures = [], clamp = 0, variant = "card", hideFigures = false }: Props = $props();
</script>

<div class:font-paper={variant === "paper"} data-clamp={clamp} data-figures={hideFigures ? 0 : figures.length}>
  {doc ? "…" : ""}
</div>
