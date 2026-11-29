<!--
  Editor-private dialog shell on bits-ui Dialog (focus trap, Esc, aria): centered dialog or right-side drawer.
  Tokens only: white surface, 1 px line, paper shadow, 6 px radius; a plain ink scrim (no blur).
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { Dialog } from "bits-ui";
  import type { Snippet } from "svelte";

  import { hu } from "../../i18n/hu";

  interface Props {
    open: boolean;
    title: string;
    description?: string;
    /** `dialog` (centered) or `drawer` (right side, full height). */
    kind?: "dialog" | "drawer";
    /** Which edge a drawer slides in from. */
    side?: "left" | "right";
    /** CSS width of the panel. */
    width?: string;
    /** Fill most of the window height (PDF preview). */
    tall?: boolean;
    children: Snippet;
    footer?: Snippet;
    onclose: () => void;
  }

  let { open, title, description, kind = "dialog", side = "right", width = "520px", tall = false, children, footer, onclose }: Props = $props();
</script>

<Dialog.Root
  {open}
  onOpenChange={(v) => {
    if (!v) onclose();
  }}
>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-ink/35" />
    <Dialog.Content
      class="fixed z-50 flex flex-col border border-line bg-paper text-ink shadow-paper outline-none {kind === 'drawer'
        ? side === 'left' ? 'inset-y-0 left-0 max-w-[calc(100vw-48px)] rounded-r-card' : 'inset-y-0 right-0 max-w-[calc(100vw-48px)] rounded-l-card'
        : 'top-1/2 left-1/2 max-h-[calc(100vh-48px)] max-w-[calc(100vw-32px)] -translate-x-1/2 -translate-y-1/2 rounded-card'}"
      style="width: {width};{tall ? ' height: calc(100vh - 48px);' : ''}"
    >
      <header class="flex items-start gap-3 border-b border-line px-5 py-3.5">
        <div class="min-w-0 flex-1">
          <Dialog.Title class="text-xl font-semibold text-ink">{title}</Dialog.Title>
          {#if description}<Dialog.Description class="mt-0.5 text-base text-ink-muted">{description}</Dialog.Description>{/if}
        </div>
        <Dialog.Close
          class="inline-flex h-8 items-center gap-1.5 rounded-control border border-transparent px-2.5 text-base text-ink hover:bg-desk"
        >
          <X size={16} aria-hidden="true" /><span>{hu.actions.close}</span>
        </Dialog.Close>
      </header>
      <div class="min-h-0 flex-1 overflow-auto">
        {@render children()}
      </div>
      {#if footer}
        <footer class="flex flex-wrap items-center justify-end gap-2 border-t border-line px-5 py-3">
          {@render footer()}
        </footer>
      {/if}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
