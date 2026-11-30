<!--
  Export choices (SPEC §5.7): which version (when there are several) and whether the student sheet or the
  Modellmegoldás, plus the two-column toggle saved in `doc.layout`. PDF → in-app print preview; Word → save straight away.
-->
<script lang="ts">
  import FileDown from "@lucide/svelte/icons/file-down";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Printer from "@lucide/svelte/icons/printer";

  import Button from "../components/Button.svelte";
  import Checkbox from "../components/Checkbox.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import type { Variant } from "./contract";
  import Modal from "./ui/Modal.svelte";

  interface Props {
    mode: "pdf" | "docx" | null;
    variant: Variant;
    busy: boolean;
    onclose: () => void;
    onconfirm: (variant: Variant) => void;
  }

  let { mode, variant = $bindable(), busy, onclose, onconfirm }: Props = $props();

  const x = hu.editor.export;
  const uid = $props.id();
</script>

<Modal open={mode !== null} title={mode === "docx" ? x.docxTitle : x.pdfTitle} {onclose}>
  <div class="flex flex-col gap-5 px-5 py-4">
    {#if sheet.groups.length > 1}
      <fieldset class="flex flex-col gap-2">
        <legend class="mb-2 text-base font-semibold text-ink">{x.whichVersion}</legend>
        <div class="flex flex-wrap gap-x-6 gap-y-2">
          {#each sheet.groups as _g, i (i)}
            <label class="flex cursor-pointer items-center gap-2.5 text-base text-ink">
              <input type="radio" class="size-[18px] accent-primary" name="export-version-{uid}" checked={variant.group === i} onchange={() => (variant = { ...variant, group: i })} />
              <span>{hu.editor.tabs.version(sheet.label(i) ?? "")}</span>
            </label>
          {/each}
        </div>
      </fieldset>
    {/if}

    <fieldset class="flex flex-col gap-2">
      <legend class="mb-2 text-base font-semibold text-ink">{x.whichSheet}</legend>
      <div class="flex flex-wrap gap-x-6 gap-y-2">
        {#each [[false, x.studentSheet], [true, x.modelSolution]] as const as [solutions, text] (text)}
          <label class="flex cursor-pointer items-center gap-2.5 text-base text-ink">
            <input type="radio" class="size-[18px] accent-primary" name="export-kind-{uid}" checked={variant.solutions === solutions} onchange={() => (variant = { ...variant, solutions })} />
            <span>{text}</span>
          </label>
        {/each}
      </div>
    </fieldset>

    <fieldset class="flex flex-col gap-2.5">
      <legend class="mb-2 text-base font-semibold text-ink">{x.layout}</legend>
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
