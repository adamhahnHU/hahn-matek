<!--
  Beállítások → Nyomtatás ("set once, keep forever"): per document type the header fields (ordered checklist with
  Fel / Le), the default answer space and the two-column toggle; for everything the heading style, points placement,
  font size, school / teacher name, working time and page numbers. A small live sample shows one task heading and the
  header block. Changes are saved by themselves; the "Mentve" note says so.
-->
<script lang="ts">
  import ArrowDown from "@lucide/svelte/icons/arrow-down";
  import ArrowUp from "@lucide/svelte/icons/arrow-up";
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import { onMount } from "svelte";

  import type { DocType } from "../bindings/DocType";
  import type { PointsPlacement } from "../bindings/PointsPlacement";
  import type { TaskNumberStyle } from "../bindings/TaskNumberStyle";
  import Checkbox from "../components/Checkbox.svelte";
  import SegmentedControl from "../components/SegmentedControl.svelte";
  import Select from "../components/Select.svelte";
  import TextField from "../components/TextField.svelte";
  import AnswerSpacePicker from "../editor/answer/AnswerSpacePicker.svelte";
  import { hu } from "../i18n/hu";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { FONT_SIZES, checklist, fontSizeId, fontSizePt, moveField, parseMinutes, toggleField, type FontSizeId } from "./print-logic";
  import PrintSample from "./PrintSample.svelte";

  const t = hu.settings.print;
  let docType: DocType = $state("temazaro");

  onMount(() => void printPrefs.load());

  const prefs = $derived(printPrefs.prefs);
  const dt = $derived(prefs[docType]);
  const rows = $derived(checklist(dt.header_fields));
  const onCount = $derived(dt.header_fields.length);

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

    <!-- Per document type -->
    <div class="flex flex-col gap-4 border-t border-line pt-4">
      <SegmentedControl
        label={t.docTypeLabel}
        value={docType}
        options={[
          { value: "temazaro", label: t.temazaro },
          { value: "gyakorlo", label: t.gyakorlo },
        ]}
        onchange={(v: DocType) => (docType = v)}
      />

      <div>
        <h4 class="text-lg font-bold text-ink">{t.headerTitle}</h4>
        <p class="mb-2 text-base text-ink-muted">{t.headerHint}</p>
        <ul class="flex max-w-md flex-col rounded-card border border-line">
          {#each rows as row, i (row.field)}
            {@const pos = dt.header_fields.indexOf(row.field)}
            <li class="flex min-h-11 items-center gap-2 px-3 py-1 {i > 0 ? 'border-t border-line' : ''} {row.on ? 'bg-paper' : 'bg-archive'}">
              <Checkbox
                label={t.fields[row.field]}
                checked={row.on}
                disabled={row.on && onCount === 1}
                onchange={(v) => printPrefs.update((p) => { p[docType].header_fields = toggleField(p[docType].header_fields, row.field, v); })}
              />
              <span class="ml-auto flex gap-1">
                {#if row.on}
                  <button
                    type="button"
                    class="inline-flex h-8 items-center gap-1.5 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:bg-archive disabled:opacity-40"
                    disabled={pos === 0}
                    aria-label="{t.fields[row.field]}: {t.up}"
                    onclick={() => printPrefs.update((p) => { p[docType].header_fields = moveField(p[docType].header_fields, row.field, -1); })}
                  >
                    <ArrowUp size={15} aria-hidden="true" />{t.up}
                  </button>
                  <button
                    type="button"
                    class="inline-flex h-8 items-center gap-1.5 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:bg-archive disabled:opacity-40"
                    disabled={pos === onCount - 1}
                    aria-label="{t.fields[row.field]}: {t.down}"
                    onclick={() => printPrefs.update((p) => { p[docType].header_fields = moveField(p[docType].header_fields, row.field, 1); })}
                  >
                    <ArrowDown size={15} aria-hidden="true" />{t.down}
                  </button>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
      </div>

      <div>
        <h4 class="text-lg font-bold text-ink">{t.answerTitle}</h4>
        <p class="mb-2 text-base text-ink-muted">{t.answerHint}</p>
        <AnswerSpacePicker value={dt.default_answer} fallback={dt.default_answer} onchange={(v) => v && printPrefs.update((p) => { p[docType].default_answer = v; })} />
      </div>

      <Checkbox label={t.twoColumns} checked={dt.two_columns} onchange={(v) => printPrefs.update((p) => { p[docType].two_columns = v; })} />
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
      </div>
    </div>
  </div>

  <!-- Live sample -->
  <aside class="sticky top-6 h-fit" aria-label={t.sampleTitle}>
    <h4 class="mb-2 text-sm font-bold tracking-caps text-ink-muted uppercase">{t.sampleTitle}</h4>
    <PrintSample {docType} />
  </aside>
</section>
