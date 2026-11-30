<!--
  In-app print preview: the real pages as crisp images (rendered by the app, so it looks the same in every window
  and never shows a blocked viewer), zoomable, with the page count, "Mentés PDF-ként" and "Nyomtatás".
-->
<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Printer from "@lucide/svelte/icons/printer";
  import ZoomIn from "@lucide/svelte/icons/zoom-in";
  import ZoomOut from "@lucide/svelte/icons/zoom-out";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { nextZoom, zoomWidthPx, ZOOM_FIT } from "./preview-logic";
  import Modal from "./ui/Modal.svelte";

  interface Props {
    open: boolean;
    /** Page images (data URLs); null while they are being prepared. */
    pages: string[] | null;
    fileName: string;
    saving: boolean;
    printing: boolean;
    onsave: () => void;
    onprint: () => void;
    onclose: () => void;
  }

  let { open, pages, fileName, saving, printing, onsave, onprint, onclose }: Props = $props();

  const x = hu.editor.export;
  let zoom: number = $state(ZOOM_FIT);

  $effect(() => {
    if (open) zoom = ZOOM_FIT;
  });
</script>

<Modal
  {open}
  title={x.previewTitle}
  description={pages ? `${fileName} · ${x.pages(pages.length)}` : fileName}
  width="min(1100px, calc(100vw - 48px))"
  tall
  {onclose}
>
  <div class="min-h-full bg-desk px-6 py-5">
    {#if pages}
      <div class="mx-auto flex flex-col items-center gap-5">
        {#each pages as src, i (i)}
          <img
            {src}
            alt={x.pageLabel(i + 1, pages.length)}
            class="block h-auto bg-paper shadow-paper"
            style="width: {zoomWidthPx(zoom) === null ? 'min(100%, 794px)' : `${zoomWidthPx(zoom)}px`}; max-width: none;"
          />
        {/each}
      </div>
    {:else}
      <p class="mt-16 flex items-center justify-center gap-3 text-body text-ink" role="status">
        <LoaderCircle size={20} class="hm-spin text-primary" aria-hidden="true" />{x.preparing}
      </p>
    {/if}
  </div>
  {#snippet footer()}
    <span class="mr-auto flex items-center gap-1.5">
      <Button variant="secondary" icon={ZoomOut} label={x.zoomOut} disabled={!pages} onclick={() => (zoom = nextZoom(zoom, -1))} />
      <span class="min-w-20 text-center text-base text-ink tabular-nums" aria-live="polite">{zoom === ZOOM_FIT ? x.fitted : x.zoomLevel(zoom)}</span>
      <Button variant="secondary" icon={ZoomIn} label={x.zoomIn} disabled={!pages} onclick={() => (zoom = nextZoom(zoom, 1))} />
      <Button variant="ghost" label={x.fitWidth} disabled={!pages || zoom === ZOOM_FIT} onclick={() => (zoom = ZOOM_FIT)} />
    </span>
    <Button variant="ghost" label={hu.actions.close} onclick={onclose} />
    <Button variant="secondary" icon={saving ? LoaderCircle : Download} label={x.savePdf} disabled={saving || !pages} onclick={onsave} />
    <Button variant="primary" icon={printing ? LoaderCircle : Printer} label={printing ? x.printing : x.printNow} disabled={printing || !pages} onclick={onprint} />
  {/snippet}
</Modal>
