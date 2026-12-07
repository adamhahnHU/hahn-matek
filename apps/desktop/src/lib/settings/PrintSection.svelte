<!--
  Beállítások → Nyomtatás ("set once, keep forever"): what holds for every document type — heading style, points
  placement, font size, school / teacher name, working time, page numbers. Headers and types live in Beállítások →
  Dokumentumtípusok. A small live sample shows one task heading. Changes are saved by themselves.
-->
<script lang="ts">
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import { onMount } from "svelte";

  import type { PointsPlacement } from "../bindings/PointsPlacement";
  import type { TaskNumberStyle } from "../bindings/TaskNumberStyle";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { FONT_SIZES, fontSizeId, fontSizePt, parseMinutes, type FontSizeId } from "./print-logic";
  import PrintSample from "./PrintSample.svelte";

  const t = hu.settings.print;

  onMount(() => void printPrefs.load());

  const prefs = $derived(printPrefs.prefs);

  const styleItems = (Object.keys(t.styles) as TaskNumberStyle[]).map((v) => ({ value: v, label: t.styles[v] }));
  const placementItems = (Object.keys(t.placements) as PointsPlacement[]).map((v) => ({ value: v, label: t.placements[v] }));
  const sizeOptions = FONT_SIZES.map((f) => ({ value: f.id as string, label: t.fontSizes[f.id] }));

  let minutesText = $state("");
  function setMinutes(v: string): void {
    minutesText = v;
    printPrefs.update((p) => { p.time_minutes = parseMinutes(v); });
  }
  let minutesFocused = false;
  $effect(() => {
    const m = prefs.time_minutes;
    if (!minutesFocused) minutesText = String(m);
  });
</script>

<section class="grid min-h-full grid-cols-[minmax(0,1fr)_21rem] gap-x-8 px-8 py-6">
  <div class="flex max-w-2xl flex-col gap-6">
    <div>
      <div class="flex items-center gap-3">
        <h3 class="text-2xl font-bold text-ink">{t.title}</h3>
        <span class="ml-auto inline-flex items-center gap-1.5 text-base text-ink-muted" role="status" aria-live="polite">
          {#if printPrefs.status === "saving"}
            <LoaderCircle size={15} class="hm-spin" aria-hidden="true" />{t.saving}
          {:else if printPrefs.status === "saved"}
            <CircleCheck size={15} class="text-ok" aria-hidden="true" />{t.saved}
          {:else if printPrefs.status === "error"}
            <CircleAlert size={15} class="text-warn-ink" aria-hidden="true" /><span class="text-warn-ink">{t.failed}</span>
          {/if}
        </span>
      </div>
      <p class="mt-1 text-base text-ink-muted">{t.intro}</p>
    </div>

    <!-- Everything -->
    <div class="flex flex-col gap-4 border-t border-line pt-4">
      <h4 class="text-lg font-bold text-ink">{t.globalTitle}</h4>

      <div class="grid grid-cols-2 gap-x-6 gap-y-4">
        <div class="flex flex-col gap-1">
          <label for="pp-style" class="text-base font-semibold text-ink">{t.headingStyle}</label>
          <Select id="pp-style" value={prefs.number_style} items={styleItems} onchange={(v) => printPrefs.update((p) => { p.number_style = v as TaskNumberStyle; })} />
        </div>
        <div class="flex flex-col gap-1">
          <label for="pp-points" class="text-base font-semibold text-ink">{t.pointsPlacement}</label>
          <Select id="pp-points" value={prefs.points_placement} items={placementItems} onchange={(v) => printPrefs.update((p) => { p.points_placement = v as PointsPlacement; })} />
        </div>
      </div>

      <div class="flex flex-col gap-1.5">
        <span class="text-base font-semibold text-ink" id="pp-font">{t.fontSize}</span>
        <div>
          <SegmentedControl
            label={t.fontSize}
            value={fontSizeId(prefs.font_size_pt)}
            options={sizeOptions}
            onchange={(v: string) => printPrefs.update((p) => { p.font_size_pt = fontSizePt(v as FontSizeId); })}
          />
        </div>
      </div>

      <div class="grid grid-cols-2 gap-x-6 gap-y-4">
        <TextField label={t.school} placeholder={t.schoolPlaceholder} bind:value={() => prefs.school_name, (v) => printPrefs.update((p) => { p.school_name = v; })} />
        <TextField label={t.teacher} placeholder={t.teacherPlaceholder} bind:value={() => prefs.teacher_name, (v) => printPrefs.update((p) => { p.teacher_name = v; })} />
        <TextField
          label={t.time}
          hint={t.timeHint}
          inputmode="numeric"
          class="max-w-40"
          bind:value={() => minutesText, setMinutes}
          onfocus={() => (minutesFocused = true)}
          onblur={() => {
            minutesFocused = false;
            minutesText = String(prefs.time_minutes);
          }}
        />
      </div>

      <div class="flex flex-col gap-2.5">
        <Checkbox label={t.showSource} checked={prefs.show_source_on_student_sheet} onchange={(v) => printPrefs.update((p) => { p.show_source_on_student_sheet = v; })} />
        <Checkbox label={t.pageNumbers} checked={prefs.page_numbers} onchange={(v) => printPrefs.update((p) => { p.page_numbers = v; })} />
        <div>
          <Checkbox label={t.hideAnswerWhileEditing} checked={prefs.hide_answer_while_editing} onchange={(v) => printPrefs.update((p) => { p.hide_answer_while_editing = v; })} />
          <p class="mt-0.5 pl-7 text-sm text-ink-muted">{t.hideAnswerWhileEditingHint}</p>
        </div>
        <div>
          <Checkbox label={t.compactSolutionStatements} checked={prefs.compact_solution_statements} onchange={(v) => printPrefs.update((p) => { p.compact_solution_statements = v; })} />
          <p class="mt-0.5 pl-7 text-sm text-ink-muted">{t.compactSolutionStatementsHint}</p>
        </div>
      </div>
    </div>
  </div>

  <!-- Live sample -->
  <aside class="sticky top-6 h-fit" aria-label={t.sampleTitle}>
    <h4 class="mb-2 text-sm font-bold tracking-caps text-ink-muted uppercase">{t.sampleTitle}</h4>
    <PrintSample />
  </aside>
</section>
