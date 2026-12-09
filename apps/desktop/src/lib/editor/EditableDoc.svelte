<!--
  One document of a sheet item (statement or solution): static paper rendering (DocView) until the teacher clicks
  it or presses "Szerkesztés", then the single live editor. Handles figure clicks and the commit/normalize step.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  import type { AnswerBlock } from "../bindings/AnswerBlock";
  import type { SheetItem } from "../bindings/SheetItem";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";
  import DocView from "../doc/DocView.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { normalizeDocSafe } from "./actions";
  import BlockEditor from "./BlockEditor.svelte";
  import { editing } from "./editing.svelte";
  import { figureRefs, isDocEmpty, plain, type GroupKey } from "./sheet-logic";
  import { pickAndUploadImage, uploadImageFile } from "./upload-image";

  interface Props {
    group: GroupKey;
    item: SheetItem;
    field: "content_doc" | "solution_doc";
    /** Shown instead of an empty document. */
    placeholder: string;
    label: string;
    /** Rendered inside sub-part `i` of the static view (answer spaces under their `a)`, `b)`, `c)`, `d)` …). */
    partSlot?: Snippet<[number]> | undefined;
    /** Per-subpart answer blocks to render inline inside the live editor when `showInlineAnswers` is true. */
    inlineAnswers?: AnswerBlock[];
    /** Keep per-subpart answer spaces inline while editing instead of hiding them. */
    showInlineAnswers?: boolean;
    /** Opens the AnswerBar slot anchored around the clicked inline answer space during editing. */
    onopenanswerslot?: ((part: number, anchor: HTMLElement) => void) | undefined;
  }

  let {
    group,
    item,
    field,
    placeholder,
    label,
    partSlot,
    inlineAnswers = [],
    showInlineAnswers = false,
    onopenanswerslot,
  }: Props = $props();

  const doc = $derived(item[field]);
  const active = $derived(sheet.isEditing(group, item.id, field));
  const empty = $derived(isDocEmpty(doc));
  let pendingSelectFigure = $state<string | null>(null);

  function start(selectFigure: string | null = null): void {
    pendingSelectFigure = selectFigure;
    sheet.startEditing({ group, itemId: item.id, field });
  }

  async function commit(raw: JsonValue): Promise<void> {
    const id = item.id;
    pendingSelectFigure = null;
    sheet.setDoc(group, id, field, raw);
    sheet.pruneUnusedFigures(group, id);
    if (sheet.isEditing(group, id, field)) sheet.stopEditing();
    const norm = await normalizeDocSafe(raw);
    if (JSON.stringify(norm) !== JSON.stringify(raw)) {
      sheet.setDoc(group, id, field, norm);
      sheet.pruneUnusedFigures(group, id);
    }
  }

  export function editFigure(ref: string): void {
    const fig = item.diagrams.find((f) => f.id === ref);
    if (!fig || fig.kind !== "parametric") return;
    const id = item.id;
    ui.openDiagramStudio({
      initial: fig.spec,
      context: item.content_doc,
      onSave: (spec) => sheet.replaceFigure(group, id, { ...fig, spec: plain<typeof fig.spec>(spec) }),
    });
  }

  function insertUploadedFigure(fig: SheetItem["diagrams"][number]): void {
    const id = item.id;
    if (sheet.isEditing(group, id, field) && editing.editor) {
      sheet.registerFigure(group, id, fig);
      editing.insertFigure(fig.id);
    } else if (field === "content_doc") {
      sheet.addFigure(group, id, fig);
    } else {
      sheet.registerFigure(group, id, fig);
    }
    ui.toast("ok", hu.editor.block.imageUploaded);
  }

  function handleUploadImage(): void {
    pickAndUploadImage({
      onUploaded: insertUploadedFigure,
      onError: () => ui.toast("error", hu.editor.block.imageUploadFailed),
    });
  }

  async function handleImageFile(file: File): Promise<void> {
    try {
      const fig = await uploadImageFile(file);
      insertUploadedFigure(fig);
    } catch {
      ui.toast("error", hu.editor.block.imageUploadFailed);
    }
  }

  /** Clicks on the static view: clicking any figure enters edit mode with that figure selected so resize/align/edit controls appear immediately. */
  function onStaticClick(e: MouseEvent): void {
    const target = e.target as HTMLElement;
    const figEl = target.closest("figure");
    if (figEl && e.currentTarget instanceof HTMLElement) {
      const shown = figureRefs(doc).filter((r) => item.diagrams.some((f) => f.id === r));
      const idx = [...e.currentTarget.querySelectorAll("figure")].indexOf(figEl);
      const ref = shown[idx];
      if (ref) {
        start(ref);
        return;
      }
    }
    start();
  }
</script>

{#if active}
  <BlockEditor
    {doc}
    figures={item.diagrams}
    {label}
    initialSelectFigure={pendingSelectFigure}
    {inlineAnswers}
    {showInlineAnswers}
    {onopenanswerslot}
    onchange={(d) => sheet.setDoc(group, item.id, field, d)}
    oncommit={(d) => void commit(d)}
    oneditfigure={editFigure}
    onuploadimage={handleUploadImage}
    onimagefile={(file) => void handleImageFile(file)}
  />
{:else}
  <div
    class="hm-static -mx-2 cursor-text rounded-control px-2 py-0.5 transition-colors hover:bg-archive"
    role="button"
    tabindex="0"
    title={hu.editor.block.clickToEdit}
    aria-label="{label} — {hu.editor.block.clickToEdit}"
    onclick={onStaticClick}
    onkeydown={(e) => {
      if (e.key === "Enter" || e.key === "F2") {
        e.preventDefault();
        start();
      }
    }}
  >
    {#if empty}
      <p class="font-paper text-body text-ink-muted italic">{placeholder}</p>
    {:else}
      <DocView {doc} figures={item.diagrams} variant="paper" {partSlot} normalizeSolution={field === "solution_doc"} />
    {/if}
  </div>
{/if}
