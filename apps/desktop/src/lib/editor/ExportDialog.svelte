<!--
  Export choices (SPEC §5.7): which sheet (A, B, Modellmegoldás A/B) and the layout toggles saved in `doc.layout`.
  PDF → in-app print preview; Word → save straight away.
-->
<script lang="ts">
  import FileDown from "@lucide/svelte/icons/file-down";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Printer from "@lucide/svelte/icons/printer";

  import type { ExportVariant } from "../bindings/ExportVariant";
  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import Modal from "./ui/Modal.svelte";

  interface Props {
    mode: "pdf" | "docx" | null;
    variant: ExportVariant;
    busy: boolean;
    onclose: () => void;
    onconfirm: (variant: ExportVariant) => void;
  }

  let { mode, variant = $bindable(), busy, onclose, onconfirm }: Props = $props();

  const x = hu.editor.export;
  const hasB = $derived(sheet.ws.doc.group_b.length > 0);
  const variants: ExportVariant[] = ["group_a", "group_b", "solutions_a", "solutions_b"];
  const needsB = (v: ExportVariant) => v === "group_b" || v === "solutions_b";
</script>

<Modal open={mode !== null} title={mode === "docx" ? x.docxTitle : x.pdfTitle} {onclose}>
  <div class="flex flex-col gap-5 px-5 py-4">
    <fieldset class="flex flex-col gap-2">
      <legend class="mb-2 text-base font-semibold text-ink">{x.whichSheet}</legend>
      {#each variants as v (v)}
        {@const off = needsB(v) && !hasB}
        <label class="flex cursor-pointer items-center gap-2.5 text-base text-ink" class:opacity-50={off}>
          <input type="radio" class="size-[18px] accent-primary" name="export-variant" value={v} checked={variant === v} disabled={off} onchange={() => (variant = v)} />
          <span>{x.variants[v]}</span>
          {#if off}<span class="text-sm text-ink-muted">({x.noGroupB})</span>{/if}
        </label>
      {/each}
    </fieldset>

    <fieldset class="flex flex-col gap-2.5">
      <legend class="mb-2 text-base font-semibold text-ink">{x.layout}</legend>
      <div>
        <Checkbox label={x.answerLines} checked={sheet.ws.doc.layout.answer_lines} onchange={(v) => sheet.setLayout("answer_lines", v)} />
        <p class="mt-0.5 pl-7 text-sm text-ink-muted">{x.answerLinesHint}</p>
      </div>
      <div>
        <Checkbox label={x.twoColumns} checked={sheet.ws.doc.layout.two_columns} onchange={(v) => sheet.setLayout("two_columns", v)} />
        <p class="mt-0.5 pl-7 text-sm text-ink-muted">{x.twoColumnsHint}</p>
      </div>
    </fieldset>
  </div>

  {#snippet footer()}
    <Button variant="ghost" label={hu.actions.cancel} onclick={onclose} />
    <Button
      variant="primary"
      icon={busy ? LoaderCircle : mode === "docx" ? FileDown : Printer}
      label={busy ? x.working : mode === "docx" ? x.saveDocx : x.preview}
      disabled={busy}
      onclick={() => onconfirm(variant)}
    />
  {/snippet}
</Modal>
