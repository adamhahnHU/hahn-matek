<!--
  Feladatbank filters (SPEC §5.2). Wide panes lay the groups out in a compact multi-column grid; narrow panes
  stack them. In the Érettségi scope only Témakör and the exam-paper choice show here (the Érettségi bar has the rest).
-->
<script lang="ts">
  import Star from "@lucide/svelte/icons/star";

  import type { Source } from "../bindings/Source";
  import type { Szint } from "../bindings/Szint";
  import type { TemakorFo } from "../bindings/TemakorFo";
  import Select, { type SelectGroup, type SelectOption } from "../components/Select.svelte";
  import ToggleChip from "../components/ToggleChip.svelte";
  import { hu } from "../i18n/hu";
  import { ui } from "../state/ui.svelte";
  import { BRANCHES, DIFFICULTIES, GRADES, LEVELS, sourceInScope, toggleIn } from "./filters";
  import { difficultyHint, difficultyLabel } from "./format";
  import { bank } from "./store.svelte";

  const NEW_SOURCE = "__new__";
  const f = $derived(bank.filters);
  const exam = $derived(f.scope === "erettsegi");

  const branchItems: SelectOption[] = [
    { value: "", label: hu.bank.filters.allBranches },
    ...BRANCHES.map((b) => ({ value: b, label: hu.bank.branches[b] })),
  ];

  const sourceItems = $derived.by((): (SelectOption | SelectGroup)[] => {
    const inScope = bank.sources.filter((s) => sourceInScope(s, f.scope));
    const opt = (s: Source): SelectOption => ({ value: s.id, label: `${s.title} ${hu.bank.filters.sourceCount(s.problem_count)}` });
    const groups: SelectGroup[] = [
      { group: hu.bank.filters.groupTextbooks, options: inScope.filter((s) => s.kind === "textbook").map(opt) },
      { group: hu.bank.filters.groupErettsegi, options: inScope.filter((s) => s.kind === "erettsegi").map(opt) },
      { group: hu.bank.filters.groupOwn, options: inScope.filter((s) => s.kind === "own" || s.kind === "worksheet").map(opt) },
    ];
    return [
      { value: "", label: hu.bank.filters.allSources },
      ...groups.filter((g) => g.options.length > 0),
      { value: NEW_SOURCE, label: hu.bank.filters.newSource },
    ];
  });

  function onSource(value: string) {
    if (value === NEW_SOURCE) {
      ui.openSettings("sources");
      return;
    }
    bank.setFilters({ ...f, sourceId: value || null });
  }
</script>

<div class="@container" role="group" aria-label={hu.bank.filters.region}>
  <div class="grid grid-cols-1 gap-x-8 gap-y-2.5 @min-[860px]:grid-cols-2 @min-[1760px]:grid-cols-3">
    {#if !exam}
      <div class="hm-row">
        <span class="hm-label" id="flt-grade">{hu.bank.filters.grade}</span>
        <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="flt-grade">
          <ToggleChip label={hu.bank.filters.all} pressed={f.evfolyam.length === 0} onclick={() => bank.setFilters({ ...f, evfolyam: [] })} />
          {#each GRADES as g (g)}
            <ToggleChip
              label={hu.bank.filters.gradeChip(g)}
              title={hu.bank.filters.gradeTitle(g)}
              pressed={f.evfolyam.includes(g)}
              onclick={() => bank.setFilters({ ...f, evfolyam: toggleIn(f.evfolyam, g) })}
            />
          {/each}
        </div>
      </div>

      <div class="hm-row">
        <span class="hm-label" id="flt-level">{hu.bank.filters.level}</span>
        <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="flt-level">
          <ToggleChip label={hu.bank.filters.all} pressed={f.szint === null} onclick={() => bank.setFilters({ ...f, szint: null })} />
          {#each LEVELS as l (l)}
            <ToggleChip
              label={hu.bank.levels[l]}
              pressed={f.szint === l}
              onclick={() => bank.setFilters({ ...f, szint: f.szint === l ? null : (l as Szint) })}
            />
          {/each}
        </div>
      </div>
    {/if}

    <div class="hm-row">
      <label class="hm-label" for="flt-branch">{hu.bank.filters.branch}</label>
      <Select
        id="flt-branch"
        class="w-full max-w-[34rem]"
        value={f.temakor ?? ""}
        items={branchItems}
        onchange={(v) => bank.setFilters({ ...f, temakor: (v || null) as TemakorFo | null })}
      />
    </div>

    {#if !exam}
      <div class="hm-row">
        <span class="hm-label" id="flt-diff">{hu.bank.filters.difficulty}</span>
        <div class="flex flex-wrap gap-1.5" role="group" aria-labelledby="flt-diff">
          {#each DIFFICULTIES as d (d)}
            <ToggleChip
              label={`${hu.bank.difficultyChip(d)} ${difficultyLabel(d)}`}
              title={difficultyHint(d)}
              pressed={f.nehezseg.includes(d)}
              onclick={() => bank.setFilters({ ...f, nehezseg: toggleIn(f.nehezseg, d) })}
            >
              {#snippet lead()}<Star size={13} strokeWidth={1.75} fill={f.nehezseg.includes(d) ? "currentColor" : "none"} aria-hidden="true" />{/snippet}
            </ToggleChip>
          {/each}
        </div>
      </div>
    {/if}

    <div class="hm-row">
      <label class="hm-label" for="flt-source">{hu.bank.filters.source}</label>
      <Select id="flt-source" class="w-full max-w-[34rem]" value={f.sourceId ?? ""} items={sourceItems} onchange={onSource} />
    </div>
  </div>
</div>

<style>
  .hm-row {
    display: grid;
    grid-template-columns: 7.75rem minmax(0, 1fr);
    align-items: center;
    gap: 0.75rem;
    min-width: 0;
  }
  .hm-label {
    font-size: var(--text-base);
    font-weight: 600;
    color: var(--color-ink-muted);
  }
</style>
