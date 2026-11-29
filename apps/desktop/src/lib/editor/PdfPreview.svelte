<!--
  In-app print preview (ADR-008): the compiled PDF in an iframe (WebView2 shows its built-in PDF viewer),
  plus "Mentés PDF-ként" and "Nyomtatás" (the iframe's own print dialog).
-->
<script lang="ts">
  import Download from "@lucide/svelte/icons/download";
  import Printer from "@lucide/svelte/icons/printer";

  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import Modal from "./ui/Modal.svelte";

  interface Props {
    url: string | null;
    fileName: string;
    pageCount: number | null;
    saving: boolean;
    onsave: () => void;
    onclose: () => void;
  }

  let { url, fileName, pageCount, saving, onsave, onclose }: Props = $props();
  let frame: HTMLIFrameElement | undefined = $state();

  function print(): void {
    try {
      frame?.contentWindow?.focus();
      frame?.contentWindow?.print();
    } catch {
      window.print();
    }
  }
</script>

<Modal
  open={url !== null}
  title={hu.editor.export.previewTitle}
  description={pageCount ? `${fileName} · ${hu.editor.export.pages(pageCount)}` : fileName}
  width="min(1100px, calc(100vw - 48px))"
  tall
  {onclose}
>
  {#if url}
    <iframe bind:this={frame} src={url} title={hu.editor.export.previewFrame} class="block h-full w-full border-0 bg-desk"></iframe>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" label={hu.actions.close} onclick={onclose} />
    <Button variant="secondary" icon={Download} label={hu.editor.export.savePdf} disabled={saving} onclick={onsave} />
    <Button variant="primary" icon={Printer} label={hu.editor.export.printNow} onclick={print} />
  {/snippet}
</Modal>
