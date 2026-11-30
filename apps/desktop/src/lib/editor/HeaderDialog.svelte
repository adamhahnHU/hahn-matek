<!--
  "Fejléc szerkesztése…" for one sheet (ADR-018 §4): the header designer in a dialog. Changes apply to this sheet only
  ("csak ennél a lapnál") and show up on the paper at once; the footer can save the result as the document type's
  default or go back to the type's header.
-->
<script lang="ts">
  import type { HeaderLayout } from "../bindings/HeaderLayout";
  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { clone, resolveDocType } from "../settings/header-logic";
  import HeaderDesigner from "../settings/HeaderDesigner.svelte";
  import type { HeaderCtx } from "../settings/header-view";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { totalPoints } from "./sheet-logic";
  import Modal from "./ui/Modal.svelte";

  interface Props {
    open: boolean;
    onclose: () => void;
  }

  let { open, onclose }: Props = $props();

  const f = hu.editor.form;
  const prefs = $derived(printPrefs.prefs);
  const typeDef = $derived(resolveDocType(prefs, sheet.ws.doc_type));
  const layout: HeaderLayout = $derived(sheet.headerLayout);
  const items = $derived(sheet.ws.doc.groups[0]?.items ?? []);
  const ctx: HeaderCtx = $derived({
    title: sheet.ws.title,
    subtitle: sheet.ws.doc.subtitle,
    date: sheet.ws.doc.date,
    group: sheet.ws.doc.groups.length > 1 ? "A" : null,
    total: totalPoints(items),
    timeMinutes: prefs.time_minutes,
    school: prefs.school_name,
    teacher: prefs.teacher_name,
    tasks: items.map((it, i) => ({ number: i + 1, points: it.points ?? null })),
  });

  function saveAsDefault(): void {
    const copy = clone(layout);
    const id = typeDef.id;
    printPrefs.update((p) => {
      const d = p.doc_types.find((x) => x.id === id);
      if (d) d.header = copy;
    });
    sheet.setHeaderLayout(null);
    ui.toast("ok", f.headerSavedAsDefault);
  }
</script>

<Modal {open} title={f.headerDialogTitle} description={f.headerDialogHint} width="min(980px, calc(100vw - 32px))" {onclose}>
  <div class="px-5 py-4">
    {#if open}
      <HeaderDesigner {layout} {ctx} fontPt={prefs.font_size_pt} onchange={(l) => sheet.setHeaderLayout(l)} />
    {/if}
  </div>
  {#snippet footer()}
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="secondary" label={f.headerSaveAsDefault} onclick={saveAsDefault} />
      <Button variant="secondary" label={f.headerReset} disabled={!sheet.hasOwnHeader} onclick={() => sheet.setHeaderLayout(null)} />
      <span class="ml-auto"></span>
      <Button variant="primary" label={f.headerDone} onclick={onclose} />
    </div>
  {/snippet}
</Modal>
