<!--
  One document of a sheet item (statement or solution): static paper rendering (DocView) until the teacher clicks
  it or presses "Szerkesztés", then the single live editor. Handles figure clicks and the commit/normalize step.
-->
<script lang="ts">
  import type { Snippet } from "svelte";

  import type { SheetItem } from "../bindings/SheetItem";
  import type { JsonValue } from "../bindings/serde_json/JsonValue";
  import DocView from "../doc/DocView.svelte";
  import { hu } from "../i18n/hu";
  import { sheet } from "../state/sheet.svelte";
  import { ui } from "../state/ui.svelte";
  import { normalizeDocSafe } from "./actions";
  import BlockEditor from "./BlockEditor.svelte";
  import { figureRefs, isDocEmpty, plain, type GroupKey } from "./sheet-logic";

  interface Props {
    group: GroupKey;
    item: SheetItem;
    field: "content_doc" | "solution_doc";
    /** Shown instead of an empty document. */
    placeholder: string;
    label: string;
    /** Rendered inside sub-part `i` of the static view (answer spaces under their `a)`, `b)` …). */
    partSlot?: Snippet<[number]> | undefined;
  }

  let { group, item, field, placeholder, label, partSlot }: Props = $props();

  const doc = $derived(item[field]);
  const active = $derived(sheet.isEditing(group, item.id, field));
  const empty = $derived(isDocEmpty(doc));

  function start(): void {
    sheet.startEditing({ group, itemId: item.id, field });
  }

  async function commit(raw: JsonValue): Promise<void> {
    const id = item.id;
    sheet.setDoc(group, id, field, raw);
    if (sheet.isEditing(group, id, field)) sheet.stopEditing();
    const norm = await normalizeDocSafe(raw);
    if (JSON.stringify(norm) !== JSON.stringify(raw)) sheet.setDoc(group, id, field, norm);
  }

  export function editFigure(ref: string): void {
    const fig = item.diagrams.find((f) => f.id === ref);
    if (!fig || fig.kind !== "parametric") return;
    const id = item.id;
    ui.openDiagramStudio({
      initial: fig.spec,
      onSave: (spec) => sheet.replaceFigure(group, id, { ...fig, spec: plain<typeof fig.spec>(spec) }),
    });
  }

  /** Clicks on the static view: a parametric figure opens the Diagram Studio, anything else starts editing. */
  function onStaticClick(e: MouseEvent): void {
    const target = e.target as HTMLElement;
    const figEl = target.closest("figure");
    if (figEl && e.currentTarget instanceof HTMLElement) {
      const shown = figureRefs(doc).filter((r) => item.diagrams.some((f) => f.id === r));
      const idx = [...e.currentTarget.querySelectorAll("figure")].indexOf(figEl);
      const ref = shown[idx];
      const fig = item.diagrams.find((f) => f.id === ref);
      if (ref && fig?.kind === "parametric") {
        editFigure(ref);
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
    onchange={(d) => sheet.setDoc(group, item.id, field, d)}
    oncommit={(d) => void commit(d)}
    oneditfigure={editFigure}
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
      <DocView {doc} figures={item.diagrams} variant="paper" {partSlot} />
    {/if}
  </div>
{/if}
