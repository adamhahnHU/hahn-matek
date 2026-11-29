<!-- Problem metadata form for the inbox review (prefilled from the suggestion; the teacher confirms). -->
<script lang="ts">
  import type { TemakorFo } from "../bindings/TemakorFo";
  import type { Tipus } from "../bindings/Tipus";
  import type { Szint } from "../bindings/Szint";
  import Select from "../components/Select.svelte";
  import { parsePoints } from "../editor/sheet-logic";
  import { hu } from "../i18n/hu";
  import type { ReviewDraft } from "./inbox-logic";
  import SourceSelect from "./SourceSelect.svelte";

  interface Props {
    draft: ReviewDraft;
    idPrefix: string;
  }

  let { draft = $bindable(), idPrefix }: Props = $props();
  const m = hu.inbox.review_.meta;
  let pointsText = $state(draft.points == null ? "" : String(draft.points));

  const grades = [9, 10, 11, 12].map((g) => ({ value: String(g), label: m.gradeOption(g) }));
  const levels = (["kozepszint", "emelt"] as Szint[]).map((v) => ({ value: v, label: hu.bank.levels[v] }));
  const branches = (Object.keys(hu.bank.branchShort) as TemakorFo[]).map((v) => ({ value: v, label: hu.bank.branchShort[v] }));
  const difficulties = [1, 2, 3, 4, 5].map((n) => ({ value: String(n), label: `${n} — ${hu.bank.difficulty[n as 1 | 2 | 3 | 4 | 5]}` }));
  const types = (["gyakorlo", "temazaro", "beugro"] as Tipus[]).map((v) => ({ value: v, label: hu.bank.tipus[v] }));

  const field = "flex min-w-0 flex-col gap-1";
  const lab = "text-sm font-semibold text-ink";
  const input = "h-8 w-full min-w-0 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted";
</script>

<div class="grid grid-cols-2 gap-x-3 gap-y-2.5">
  <div class={field}>
    <label class={lab} for="{idPrefix}-grade">{m.grade}</label>
    <Select id="{idPrefix}-grade" items={grades} value={String(draft.evfolyam)} onchange={(v) => (draft.evfolyam = Number(v))} />
  </div>
  <div class={field}>
    <label class={lab} for="{idPrefix}-level">{m.level}</label>
    <Select id="{idPrefix}-level" items={levels} value={draft.szint} onchange={(v) => (draft.szint = v as Szint)} />
  </div>
  <div class="{field} col-span-2">
    <label class={lab} for="{idPrefix}-branch">{m.branch}</label>
    <Select id="{idPrefix}-branch" items={branches} value={draft.temakor_fo} onchange={(v) => (draft.temakor_fo = v as TemakorFo)} />
  </div>
  <div class="{field} col-span-2">
    <label class={lab} for="{idPrefix}-sub">{m.subtopic}</label>
    <input id="{idPrefix}-sub" class={input} bind:value={draft.temakor_al} />
  </div>
  <div class={field}>
    <label class={lab} for="{idPrefix}-diff">{m.difficulty}</label>
    <Select id="{idPrefix}-diff" items={difficulties} value={String(draft.nehezseg)} onchange={(v) => (draft.nehezseg = Number(v))} />
  </div>
  <div class={field}>
    <label class={lab} for="{idPrefix}-type">{m.type}</label>
    <Select id="{idPrefix}-type" items={types} value={draft.tipus} onchange={(v) => (draft.tipus = v as Tipus)} />
  </div>
  <div class={field}>
    <label class={lab} for="{idPrefix}-points">{m.points}</label>
    <input
      id="{idPrefix}-points"
      class={input}
      inputmode="numeric"
      bind:value={pointsText}
      onblur={() => {
        draft.points = parsePoints(pointsText);
        pointsText = draft.points == null ? "" : String(draft.points);
      }}
    />
  </div>
  <div class={field}>
    <label class={lab} for="{idPrefix}-ref">{m.sourceRef}</label>
    <input id="{idPrefix}-ref" class={input} placeholder={m.sourceRefHint} bind:value={draft.source_ref} />
  </div>
  <div class="{field} col-span-2">
    <label class={lab} for="{idPrefix}-source">{m.source}</label>
    <SourceSelect id="{idPrefix}-source" label={m.source} noneLabel={m.sourceNone} value={draft.source_id} onchange={(id) => (draft.source_id = id)} />
  </div>
</div>
