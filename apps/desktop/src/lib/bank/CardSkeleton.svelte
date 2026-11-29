<!-- Placeholder card while a page of results loads: same footprint as a card, a slow calm pulse, no spinner. -->
<script lang="ts">
  import { hu } from "../i18n/hu";
</script>

<div class="hm-pulse rounded-card border border-line bg-paper px-3 pt-3 pb-3" role="status" aria-label={hu.bank.card.loadingRow}>
  <div class="flex items-center gap-3">
    <span class="size-5 rounded-control bg-desk"></span>
    <span class="h-3.5 w-14 rounded-control bg-desk"></span>
    <span class="h-3.5 w-40 rounded-control bg-desk"></span>
  </div>
  <div class="mt-3 ml-8 flex flex-col gap-2">
    <span class="h-3.5 w-[92%] rounded-control bg-desk"></span>
    <span class="h-3.5 w-[78%] rounded-control bg-desk"></span>
  </div>
  <div class="mt-4 ml-8 flex items-center justify-between">
    <span class="h-3.5 w-32 rounded-control bg-desk"></span>
    <span class="h-9 w-56 rounded-control bg-desk"></span>
  </div>
</div>

<style>
  .hm-pulse {
    animation: hm-pulse 1.6s ease-in-out infinite;
  }
  @keyframes hm-pulse {
    50% {
      opacity: 0.6;
    }
  }
</style>
