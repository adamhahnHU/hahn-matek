<!--
  Érettségi filter bar (Addendum A.2), only in the Érettségi scope: Év, Időszak, Szint, Rész — composable with
  Témakör and the search box. Year + session + level pick one paper → canonical order with part dividers.
-->
<script lang="ts">
  import type { ExamLevel } from "../bindings/ExamLevel";
  import type { ExamPart } from "../bindings/ExamPart";
  import type { ExamSession } from "../bindings/ExamSession";
  import Select, { type SelectOption } from "../components/Select.svelte";
  import ToggleChip from "../components/ToggleChip.svelte";
  import { hu } from "../i18n/hu";
  import { EXAM_LEVELS, EXAM_PARTS, EXAM_SESSIONS } from "./filters";
  import { bank } from "./store.svelte";

  const f = $derived(bank.filters);
  const e = hu.bank.exam;

  const yearItems = $derived<SelectOption[]>([
    { value: "", label: e.allYears },
    ...bank.examYears.map((y) => ({ value: String(y), label: e.yearOption(y) })),
  ]);
</script>

<div class="flex flex-wrap items-center gap-x-7 gap-y-2.5" role="group" aria-label={e.region}>
  <div class="flex items-center gap-2.5">
    <label class="text-base font-semibold text-ink-muted" for="flt-exam-year">{e.year}</label>
    <Select id="flt-exam-year" class="w-36" value={f.examYear != null ? String(f.examYear) : ""} items={yearItems} onchange={(v) => bank.setFilters({ ...f, examYear: v ? Number(v) : null })} />
  </div>

  <div class="flex items-center gap-2.5">
    <span class="text-base font-semibold text-ink-muted" id="flt-exam-session">{e.session}</span>
    <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="flt-exam-session">
      <ToggleChip label={e.all} pressed={f.examSession === null} onclick={() => bank.setFilters({ ...f, examSession: null })} />
      {#each EXAM_SESSIONS as s (s)}
        <ToggleChip label={e.sessions[s]} pressed={f.examSession === s} onclick={() => bank.setFilters({ ...f, examSession: f.examSession === s ? null : (s as ExamSession) })} />
      {/each}
    </div>
  </div>

  <div class="flex items-center gap-2.5">
    <span class="text-base font-semibold text-ink-muted" id="flt-exam-level">{e.level}</span>
    <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="flt-exam-level">
      <ToggleChip label={e.all} pressed={f.examLevel === null} onclick={() => bank.setFilters({ ...f, examLevel: null })} />
      {#each EXAM_LEVELS as l (l)}
        <ToggleChip label={e.levels[l]} pressed={f.examLevel === l} onclick={() => bank.setFilters({ ...f, examLevel: f.examLevel === l ? null : (l as ExamLevel) })} />
      {/each}
    </div>
  </div>

  <div class="flex items-center gap-2.5">
    <span class="text-base font-semibold text-ink-muted" id="flt-exam-part">{e.part}</span>
    <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="flt-exam-part">
      <ToggleChip label={e.all} pressed={f.examPart === null} onclick={() => bank.setFilters({ ...f, examPart: null })} />
      {#each EXAM_PARTS as p (p)}
        <ToggleChip label={p} pressed={f.examPart === p} onclick={() => bank.setFilters({ ...f, examPart: f.examPart === p ? null : (p as ExamPart) })} />
      {/each}
    </div>
  </div>
</div>
