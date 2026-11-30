<!--
  Szerkesztő és előnézet (right pane, SPEC §5.3): pane header with autosave status, (A) / (B) / Modellmegoldás tabs,
  the Matematikai Eszköztár while a block is edited, the white A4 sheet on the desk, and the bottom action bar
  (blank task, B Csoport, Modellmegoldás, Word, Nyomtatás / PDF).
-->
<script lang="ts">
  import "./editor.css";

  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import Columns2 from "@lucide/svelte/icons/columns-2";
  import FileDown from "@lucide/svelte/icons/file-down";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import GraduationCap from "@lucide/svelte/icons/graduation-cap";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Maximize2 from "@lucide/svelte/icons/maximize-2";
  import Printer from "@lucide/svelte/icons/printer";
  import Settings from "@lucide/svelte/icons/settings";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import WandSparkles from "@lucide/svelte/icons/wand-sparkles";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { onDestroy, onMount, tick } from "svelte";

  import { api } from "../api/commands";
  import ComposerDialog from "../composer/ComposerDialog.svelte";
  import { composer } from "../composer/composer.svelte";
  import type { ExportVariant } from "../bindings/ExportVariant";
  import type { Worksheet } from "../bindings/Worksheet";
  import Button from "../components/Button.svelte";
  import { errorText } from "../errors";
  import { hu } from "../i18n/hu";
  import { sheet, type SheetTab } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { ai } from "./ai.svelte";
  import { editing } from "./editing.svelte";
  import ExportDialog from "./ExportDialog.svelte";
  import { baseName, blobFromBase64, downloadBase64, inDesktopApp, pickSavePath } from "./files";
  import GroupBTab from "./GroupBTab.svelte";
  import MathRibbon from "./MathRibbon.svelte";
  import PdfPreview from "./PdfPreview.svelte";
  import SheetForm from "./SheetForm.svelte";
  import { exportFileName, huTime, plain } from "./sheet-logic";
  import SheetPaper from "./SheetPaper.svelte";
  import SolutionsTab from "./SolutionsTab.svelte";

  const e = hu.editor;

  let scroller: HTMLDivElement | undefined = $state();
  let ribbonHeight = $state(0);
  let lastRibbonHeight = 0;

  // ---- tabs ------------------------------------------------------------------------------------------------------
  const tabs: { id: SheetTab; label: string }[] = [
    { id: "A", label: e.tabs.groupA },
    { id: "B", label: e.tabs.groupB },
    { id: "solutions", label: e.tabs.solutions },
  ];

  function selectTab(id: SheetTab): void {
    if (sheet.tab === id) return;
    editing.commit();
    sheet.stopEditing();
    sheet.tab = id;
    scroller?.scrollTo({ top: 0 });
  }

  function onTabKey(ev: KeyboardEvent, i: number): void {
    const step = ev.key === "ArrowRight" ? 1 : ev.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    ev.preventDefault();
    const next = tabs[(i + step + tabs.length) % tabs.length]!;
    selectTab(next.id);
    document.getElementById(`hm-tab-${next.id}`)?.focus();
  }

  // ---- ribbon: keep the edited block where it was when the ribbon appears / disappears -------------------------
  $effect(() => {
    const h = ribbonHeight;
    if (scroller && h !== lastRibbonHeight) {
      scroller.scrollTop += h - lastRibbonHeight;
      lastRibbonHeight = h;
    }
  });

  // ---- click outside the edited block commits -------------------------------------------------------------------
  function onPointerDownCapture(ev: PointerEvent): void {
    if (!sheet.editing || ui.diagramStudio) return;
    const target = ev.target as Element | null;
    if (!target || !target.isConnected) return;
    if (target.closest("[data-hm-editing], [data-hm-keep-editing], [role='dialog']")) return;
    editing.commit();
  }

  // ---- undo bar ---------------------------------------------------------------------------------------------------
  let undoTimer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => {
    const r = sheet.lastRemoved;
    if (undoTimer) clearTimeout(undoTimer);
    if (r) undoTimer = setTimeout(() => (sheet.lastRemoved = null), 9000);
  });

  // ---- actions ------------------------------------------------------------------------------------------------------
  const aiReason = $derived(ai.unavailable);
  const hasItems = $derived(sheet.ws.doc.group_a.length > 0);

  async function addBlank(): Promise<void> {
    if (sheet.tab !== "A") selectTab("A");
    const it = sheet.addBlank();
    await tick();
    document.querySelector(`[data-item-id="${it.id}"]`)?.scrollIntoView({ block: "center", behavior: "smooth" });
  }

  function startGroupB(): void {
    selectTab("B");
    if (sheet.ws.doc.group_b.length === 0) void ai.generateGroupB();
    else ai.confirmRegenerate = true;
  }

  function startSolutions(): void {
    selectTab("solutions");
    void ai.generateAllSolutions(sheet.solutionsGroup);
  }

  // ---- export -----------------------------------------------------------------------------------------------------
  let exportMode: "pdf" | "docx" | null = $state(null);
  let variant: ExportVariant = $state("group_a");
  let exportBusy = $state(false);
  let preview: { url: string; b64: string; fileName: string; pageCount: number | null; variant: ExportVariant; ws: Worksheet } | null =
    $state(null);
  let previewSaving = $state(false);

  function defaultVariant(): ExportVariant {
    const hasB = sheet.ws.doc.group_b.length > 0;
    if (sheet.tab === "B" && hasB) return "group_b";
    if (sheet.tab === "solutions") return sheet.solutionsGroup === "group_b" && hasB ? "solutions_b" : "solutions_a";
    return "group_a";
  }

  function openExport(mode: "pdf" | "docx"): void {
    editing.commit();
    variant = defaultVariant();
    exportMode = mode;
  }

  async function confirmExport(v: ExportVariant): Promise<void> {
    if (exportBusy || !exportMode) return;
    exportBusy = true;
    const worksheet = plain<Worksheet>(sheet.ws);
    try {
      if (exportMode === "docx") {
        if (inDesktopApp()) {
          const path = await pickSavePath(exportFileName(worksheet.title, worksheet.doc_type, v, "docx"), "docx");
          if (!path) return;
          const r = await api.exportDocx({ worksheet, variant: v, save_path: path });
          ui.toast("ok", e.export.savedTo(baseName(r.saved_path ?? path)));
        } else {
          const r = await api.exportDocx({ worksheet, variant: v, save_path: null });
          if (r.bytes_base64) downloadBase64(r.bytes_base64, r.file_name, "docx");
          ui.toast("ok", e.export.downloaded(r.file_name));
        }
        exportMode = null;
      } else {
        const r = await api.exportPdf({ worksheet, variant: v, save_path: null });
        if (!r.bytes_base64) throw { code: "export_failed" };
        exportMode = null;
        preview = {
          url: URL.createObjectURL(blobFromBase64(r.bytes_base64, "pdf")),
          b64: r.bytes_base64,
          fileName: r.file_name,
          pageCount: r.page_count,
          variant: v,
          ws: worksheet,
        };
      }
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      exportBusy = false;
    }
  }

  async function savePreview(): Promise<void> {
    const p = preview;
    if (!p || previewSaving) return;
    previewSaving = true;
    try {
      if (inDesktopApp()) {
        const path = await pickSavePath(p.fileName, "pdf");
        if (!path) return;
        const r = await api.exportPdf({ worksheet: p.ws, variant: p.variant, save_path: path });
        ui.toast("ok", e.export.savedTo(baseName(r.saved_path ?? path)));
      } else {
        downloadBase64(p.b64, p.fileName, "pdf");
        ui.toast("ok", e.export.downloaded(p.fileName));
      }
    } catch (err) {
      ui.toast("error", errorText(err));
    } finally {
      previewSaving = false;
    }
  }

  function closePreview(): void {
    if (preview) URL.revokeObjectURL(preview.url);
    preview = null;
  }

  function onWindowKey(ev: KeyboardEvent): void {
    if ((ev.ctrlKey || ev.metaKey) && !ev.altKey && (ev.key === "p" || ev.key === "P")) {
      ev.preventDefault();
      if (!preview) openExport("pdf");
    }
  }

  // ---- lifecycle ---------------------------------------------------------------------------------------------------
  let settingsWasOpen = false;
  $effect(() => {
    const open = ui.settingsOpen;
    if (settingsWasOpen && !open) void ai.refreshStatus();
    settingsWasOpen = open;
  });

  onMount(() => {
    void sheet.restore();
    void ai.refreshStatus();
    const flush = () => void sheet.flush();
    window.addEventListener("beforeunload", flush);
    return () => window.removeEventListener("beforeunload", flush);
  });

  // Notices stack just above the action bar (bottom right of this pane), never over the sheet controls or the tabs.
  let actionBarHeight = $state(0);
  $effect(() => {
    document.documentElement.style.setProperty("--hm-toast-bottom", `${actionBarHeight + 12}px`);
  });
  onDestroy(() => document.documentElement.style.removeProperty("--hm-toast-bottom"));

  const saveText = $derived(
    sheet.saveStatus === "saving"
      ? e.save.saving
      : sheet.saveStatus === "saved"
        ? huTime(sheet.lastSavedAt)
          ? e.save.savedAt(huTime(sheet.lastSavedAt))
          : e.save.saved
        : "",
  );
  const total = $derived(sheet.tab === "B" ? sheet.totalB : sheet.totalA);
</script>

<svelte:window onkeydown={onWindowKey} onpointerdowncapture={onPointerDownCapture} />

<div class="flex h-full min-h-0 flex-col bg-desk">
  <!-- Pane header -->
  <div class="flex h-11 shrink-0 items-center gap-3 border-b border-line bg-paper px-4">
    <h2 class="shrink-0 text-sm font-semibold tracking-caps whitespace-nowrap text-ink-muted uppercase">{e.heading}</h2>
    <!-- Below ~1400 px only the icon stays (the text is its tooltip), so the header never wraps. -->
    <span class="inline-flex min-w-0 items-center gap-1.5 text-sm whitespace-nowrap text-ink-muted" role="status" aria-live="polite" title={saveText}>
      {#if sheet.saveStatus === "saving"}
        <LoaderCircle size={14} class="hm-spin shrink-0" aria-hidden="true" /><span class="hidden min-[1400px]:inline">{saveText}</span>
      {:else if sheet.saveStatus === "saved"}
        <CircleCheck size={14} class="shrink-0 text-ok" aria-hidden="true" /><span class="hidden min-[1400px]:inline">{saveText}</span>
      {:else if sheet.saveStatus === "error"}
        <CircleAlert size={14} class="shrink-0 text-warn-ink" aria-hidden="true" /><span class="text-warn-ink">{e.save.failed}</span>
      {/if}
      <span class="sr-only min-[1400px]:hidden">{saveText}</span>
    </span>
    <span class="ml-auto"></span>
    <Button variant="secondary" icon={WandSparkles} label={hu.composer.button} title={hu.composer.buttonTitle} onclick={() => composer.show()} />
    {#if ui.paneMode === "editor"}
      <Button variant="ghost" icon={Columns2} label={e.splitView} title={e.splitViewTitle} onclick={() => ui.togglePane("editor")} />
    {:else}
      <Button variant="ghost" icon={Maximize2} label={e.fullView} title={e.fullViewTitle} onclick={() => ui.togglePane("editor")} />
    {/if}
  </div>

  <!-- Tabs -->
  <div class="flex shrink-0 items-end gap-1 border-b border-line bg-desk px-4 pt-2" role="tablist" aria-label={e.tabs.label}>
    {#each tabs as t, i (t.id)}
      {@const on = sheet.tab === t.id}
      <button
        id="hm-tab-{t.id}"
        type="button"
        role="tab"
        aria-selected={on}
        tabindex={on ? 0 : -1}
        class="-mb-px flex h-10 items-center gap-2 rounded-t-card border px-4 text-base transition-colors {on
          ? 'border-line border-b-paper bg-paper font-semibold text-ink'
          : 'border-transparent text-ink-muted hover:bg-archive hover:text-ink'}"
        onclick={() => selectTab(t.id)}
        onkeydown={(ev) => onTabKey(ev, i)}
      >
        {t.label}
        {#if t.id === "A" && sheet.ws.doc.group_a.length}<span class="text-sm font-normal text-ink-muted tabular-nums">{sheet.ws.doc.group_a.length}</span>{/if}
        {#if t.id === "B" && sheet.ws.doc.group_b.some((x) => x.verification?.status === "manual_check")}
          <span class="size-2 rounded-control bg-warn-line" aria-label={e.groupB.manualCheck}></span>
        {/if}
      </button>
    {/each}
  </div>

  {#if composer.visibleNote}
    <div class="flex shrink-0 items-start gap-3 border-b border-line bg-paper px-4 py-2" role="status" data-testid="composer-note">
      <WandSparkles size={16} class="mt-1 shrink-0 text-primary" aria-hidden="true" />
      <p class="min-w-0 flex-1 text-base text-ink"><strong class="font-semibold">{hu.composer.noteHeading}:</strong> {composer.visibleNote}</p>
      <Button variant="ghost" label={hu.actions.close} title={hu.composer.noteDismiss} onclick={() => composer.dismissNote()} />
    </div>
  {/if}

  {#if sheet.editing}
    <div bind:clientHeight={ribbonHeight} class="shrink-0">
      <MathRibbon />
    </div>
  {/if}

  <!-- The desk -->
  <div bind:this={scroller} class="hm-desk min-h-0 flex-1 overflow-auto px-4 py-5" role="tabpanel" aria-labelledby="hm-tab-{sheet.tab}">
    {#if sheet.tab === "A"}
      {#if !sheet.editing}<div class="hm-sheet-width mb-4"><SheetForm {total} /></div>{/if}
      <SheetPaper />
    {:else if sheet.tab === "B"}
      <GroupBTab />
    {:else}
      <SolutionsTab />
    {/if}
    <div class="h-6"></div>
  </div>

  {#if sheet.lastRemoved}
    <div class="flex shrink-0 items-center gap-3 border-t border-line bg-paper px-4 py-2" role="status">
      <p class="flex-1 text-base text-ink">{e.block.deleted(sheet.lastRemoved.number)}</p>
      <Button variant="secondary" icon={Undo2} label={e.block.undo} onclick={() => sheet.undoRemove()} />
      <Button variant="ghost" label={hu.actions.close} onclick={() => (sheet.lastRemoved = null)} />
    </div>
  {/if}

  <!-- Action bar -->
  <div bind:clientHeight={actionBarHeight} class="shrink-0 border-t border-line bg-paper px-4 py-2.5">
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="secondary" icon={FilePlus} label={e.actions.addBlank} onclick={() => void addBlank()} />
      <span class="mx-1 h-6 w-px bg-line" aria-hidden="true"></span>
      <Button
        variant="secondary"
        icon={ai.groupBBusy ? LoaderCircle : Sparkles}
        label={e.actions.generateB}
        title={aiReason ?? (hasItems ? e.actions.generateBTitle : e.actions.noItemsReason)}
        disabled={!!aiReason || !hasItems || ai.groupBBusy}
        onclick={startGroupB}
      />
      <Button
        variant="secondary"
        icon={ai.solutionsRun ? LoaderCircle : GraduationCap}
        label={e.actions.modelSolution}
        title={aiReason ?? (hasItems ? e.actions.modelSolutionTitle : e.actions.noItemsReason)}
        disabled={!!aiReason || !hasItems || !!ai.solutionsRun}
        onclick={startSolutions}
      />
      <span class="ml-auto"></span>
      <Button variant="secondary" icon={FileDown} label={e.actions.docx} title={e.actions.docxTitle} disabled={!hasItems} onclick={() => openExport("docx")} />
      <Button variant="primary" icon={Printer} label={e.actions.print} title={e.actions.printTitle} disabled={!hasItems} onclick={() => openExport("pdf")} />
    </div>
    {#if aiReason}
      <p class="mt-1.5 flex flex-wrap items-center gap-2 text-sm text-ink-muted">
        {aiReason}
        {#if ui.online && !ai.configured}
          <button type="button" class="inline-flex items-center gap-1 font-semibold text-primary underline underline-offset-2" onclick={() => ui.openSettings("ai")}>
            <Settings size={14} aria-hidden="true" />{e.actions.openAiSettings}
          </button>
        {/if}
      </p>
    {/if}
  </div>
</div>

<ComposerDialog />
<ExportDialog mode={exportMode} bind:variant busy={exportBusy} onclose={() => (exportMode = null)} onconfirm={(v) => void confirmExport(v)} />
<PdfPreview url={preview?.url ?? null} fileName={preview?.fileName ?? ""} pageCount={preview?.pageCount ?? null} saving={previewSaving} onsave={() => void savePreview()} onclose={closePreview} />
