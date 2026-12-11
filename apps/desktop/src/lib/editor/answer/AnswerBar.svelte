<!--
  Válaszhely bar under a task (ADR-019). A task without a) b) c) parts has one button ("Válaszhely: 6 sor"). A task with
  parts offers "Részfeladatonként": one button per part plus "A feladat végén", each opening the same panel; and
  "Egy közös hely" to go back to a single space at the end of the task.
-->
<script lang="ts">
  import type { AnswerSpace } from "../../bindings/AnswerSpace";
  import type { SheetItem } from "../../bindings/SheetItem";
  import Button from "../../components/Button.svelte";
  import { hu } from "../../i18n/hu";
  import { sheet } from "../../state/sheet.svelte";
  import type { GroupKey } from "../sheet-logic";
  import { orphanParts, isPerPart, partLabel, setSlot, singleSpace, spaceAt, statementCount, toPerPart, toSingle } from "../answer-parts";
  import AnswerSpacePicker from "./AnswerSpacePicker.svelte";

  interface Props {
    group: GroupKey;
    item: SheetItem;
    /** Number of `a) b) c)` parts found in the task text. */
    parts: number;
  }

  let { group, item, parts }: Props = $props();

  const a = hu.editor.answer;
  const none: AnswerSpace = { kind: "none" };

  const blocks = $derived(item.answers);
  const statements = $derived(statementCount(item.content_doc));
  const perPart = $derived(isPerPart(blocks, parts));
  const orphans = $derived(orphanParts(blocks, parts));
  /** A single space, even when the text lost its parts: orphans count as the end space until the teacher changes it. */
  const single = $derived.by(() => {
    if (!blocks) return null;
    return singleSpace(blocks.length > 1 || blocks[0]?.part !== null ? blocks.map((b) => ({ ...b, part: b.part !== null && b.part < parts ? b.part : null })) : blocks);
  });
  const effective = $derived(item.answers ? (singleSpace(item.answers) ?? none) : sheet.defaultAnswer);

  let pickers: Record<string, AnswerSpacePicker | undefined> = {};

  /** Opens the picker for `part` (`null` = end of task), anchored directly to the clicked preview element if provided. */
  export function open(part: number | null, anchor?: HTMLElement | null): void {
    const key = part === null ? "end" : String(part);
    void pickers[key]?.openAt(anchor ?? null);
  }

  function set(part: number | null, space: AnswerSpace | null): void {
    sheet.setAnswers(group, item.id, setSlot(blocks, part, space));
  }
</script>

<div class="mt-2.5 flex flex-wrap items-center gap-1.5" role="group" aria-label={a.barLabel} data-answer-bar>
  {#if perPart}
    <span class="mr-0.5 text-base font-semibold text-ink">{a.label}:</span>
    {#each Array.from({ length: parts }, (_, j) => j) as j (j)}
      <span data-answer-slot={j} class="inline-flex">
        <AnswerSpacePicker
          bind:this={pickers[String(j)]}
          structured
          {statements}
          context={item.content_doc}
          label={partLabel(j)}
          title={a.partTitle(partLabel(j))}
          value={spaceAt(blocks, j)}
          fallback={none}
          onchange={(v) => set(j, v)}
        />
      </span>
    {/each}
    <span data-answer-slot="end" class="inline-flex">
      <AnswerSpacePicker
        bind:this={pickers["end"]}
        structured
        {statements}
        context={item.content_doc}
        label={a.atEnd}
        title={a.partTitle(a.atEnd.toLowerCase())}
        value={spaceAt(blocks, null)}
        fallback={none}
        onchange={(v) => set(null, v)}
      />
    </span>
    <Button variant="ghost" label={a.common} title={a.commonTitle} onclick={() => sheet.setAnswers(group, item.id, toSingle(spaceAt(blocks, 0).kind === "none" ? null : spaceAt(blocks, 0)))} />
  {:else}
    <span data-answer-slot="end" class="inline-flex">
      <AnswerSpacePicker
        bind:this={pickers["end"]}
        structured
        {statements}
        context={item.content_doc}
        value={single}
        fallback={sheet.defaultAnswer}
        allowDefault
        onchange={(v) => sheet.setAnswers(group, item.id, toSingle(v))}
      />
    </span>
    {#if parts > 0}
      <Button variant="secondary" label={a.perPart} title={a.perPartTitle} onclick={() => sheet.setAnswers(group, item.id, toPerPart(effective, parts))} />
    {/if}
  {/if}
</div>
{#if orphans.length > 0}
  <p class="mt-1 text-sm text-warn-ink" role="status">{parts === 0 ? a.orphanAll : a.orphan(orphans.map(partLabel).join(", "))}</p>
{/if}
