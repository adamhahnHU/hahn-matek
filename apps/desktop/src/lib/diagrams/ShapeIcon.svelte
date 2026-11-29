<!-- Tiny line drawings for the shape picker tiles (decorative; the tile always has a text label). -->
<script lang="ts">
  import type { ShapeKind } from "../bindings/ShapeKind";

  let { shape }: { shape: ShapeKind } = $props();

  const solid: Record<ShapeKind, string> = {
    parallelogram: "M3 22 L11 8 L29 8 L21 22 Z",
    trapezoid: "M3 22 L10 8 L22 8 L29 22 Z",
    rhombus: "M16 3 L28 15 L16 27 L4 15 Z",
    kite: "M16 3 L25 11 L16 29 L7 11 Z",
    rectangle: "M4 8 H28 V24 H4 Z",
    cube: "M4 11 H19 V26 H4 Z M4 11 L11 4 H26 L19 11 M26 4 V19 L19 26",
    cuboid: "M3 13 H21 V26 H3 Z M3 13 L10 6 H28 L21 13 M28 6 V19 L21 26",
    cylinder: "M6 8 V24 M26 8 V24 M6 24 A10 3.5 0 0 0 26 24 M6 8 A10 3.5 0 0 0 26 8 A10 3.5 0 0 0 6 8",
    pyramid: "M4 24 H20 L27 18 M4 24 L16 4 L20 24 M16 4 L27 18",
    cone: "M5 23 L16 4 L27 23 M5 23 A11 3.8 0 0 0 27 23",
    sphere: "M16 4 A12 12 0 1 0 16.01 4 M4 16 A12 4 0 0 0 28 16",
  };
  const dashed: Partial<Record<ShapeKind, string>> = {
    cube: "M4 26 L11 19 H26 M11 19 V4",
    cuboid: "M3 26 L10 19 H28 M10 19 V6",
    cylinder: "M6 24 A10 3.5 0 0 1 26 24",
    pyramid: "M4 24 L11 18 H27 M11 18 L16 4",
    cone: "M5 23 A11 3.8 0 0 1 27 23",
    sphere: "M4 16 A12 4 0 0 1 28 16",
    kite: "M7 11 H25 M16 3 V29",
  };
</script>

<svg viewBox="0 0 32 32" width="32" height="32" aria-hidden="true" class="shrink-0">
  <path d={solid[shape]} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" />
  {#if dashed[shape]}
    <path d={dashed[shape]} fill="none" stroke="currentColor" stroke-width="1.3" stroke-dasharray="2.5 2" />
  {/if}
</svg>
