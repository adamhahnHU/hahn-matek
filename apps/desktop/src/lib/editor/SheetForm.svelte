<!--
  Sheet settings above the paper (SPEC §5.3): Cím, Típus (any document type), Fejléc button, subtitle/date when the header prints them,
  and the live point total.
-->
<script lang="ts">
  import PanelTop from "@lucide/svelte/icons/panel-top";

  import Button from "../components/Button.svelte";
  import Select from "../components/Select.svelte";
  import { hu } from "../i18n/hu";
  import { resolveDocType, usesDate, usesSubtitle } from "../settings/header-logic";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { sheet } from "../state/sheet.svelte";
  import AnswerSpacePicker from "./answer/AnswerSpacePicker.svelte";
  import HeaderDialog from "./HeaderDialog.svelte";

  interface Props {
    total: number;
  }

  let { total }: Props = $props();

  const f = hu.editor.form;
  const uid = $props.id();

  const typeDef = $derived(resolveDocType(printPrefs.prefs, sheet.ws.doc_type));
  const typeItems = $derived(printPrefs.prefs.doc_types.map((d) => ({ value: d.id as string, label: d.name })));
  const layout = $derived(sheet.headerLayout);
  const showSubtitle = $derived(usesSubtitle(layout));
  const showDate = $derived(usesDate(layout));
  let headerOpen = $state(false);
</script>

<section class="hm-form rounded-card border border-line bg-paper px-4 py-3" aria-label={f.title}>
  <div class="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-2.5">
    <label for="title-{uid}" class="text-base font-semibold text-ink">{f.title}</label>
    <input
      id="title-{uid}"
      class="h-9 w-full min-w-0 rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
      placeholder={f.titlePlaceholder}
      value={sheet.ws.title}
      oninput={(e) => sheet.setTitle(e.currentTarget.value)}
    />

    <label for="type-{uid}" class="text-base font-semibold text-ink">{f.type}</label>
    <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <Select id="type-{uid}" class="min-w-56" value={typeDef.id} items={typeItems} onchange={(v) => sheet.setDocType(v)} />
      <Button variant="secondary" icon={PanelTop} label={f.headerButton} onclick={() => (headerOpen = true)} />
      {#if sheet.hasOwnHeader}<span class="text-base text-ink-muted">{f.headerOwn}</span>{/if}
      <strong class="ml-auto text-base font-semibold text-ink tabular-nums" aria-live="polite">{f.total(total)}</strong>
    </div>

    {#if showSubtitle || showDate}
      <label for="sub-{uid}" class="text-base font-semibold text-ink">{showSubtitle ? f.subtitle : f.date}</label>
      <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
        {#if showSubtitle}
          <input
            id="sub-{uid}"
            class="h-9 min-w-[12em] flex-[2] rounded-control border border-line-strong bg-paper px-2.5 text-base text-ink hover:border-ink-muted"
            placeholder={f.subtitlePlaceholder}
            value={sheet.ws.doc.subtitle}
            oninput={(e) => sheet.setSubtitle(e.currentTarget.value)}
          />
        {/if}
        {#if showDate}
          <label class="flex min-w-[12em] flex-1 items-center gap-2 text-base font-semibold text-ink">
            {#if showSubtitle}{f.date}{/if}
            <input
              id={showSubtitle ? undefined : `sub-${uid}`}
              class="h-9 min-w-0 flex-1 rounded-control border border-line-strong bg-paper px-2.5 text-base font-normal text-ink hover:border-ink-muted"
              placeholder={f.datePlaceholder}
              value={sheet.ws.doc.date}
              oninput={(e) => sheet.setDate(e.currentTarget.value)}
            />
          </label>
        {/if}
      </div>
    {/if}

    <span class="text-base font-semibold text-ink">{hu.editor.answer.label}</span>
    <div>
      <AnswerSpacePicker
        label={f.answerDefault}
        title={hu.editor.answer.sheetTitle}
        value={sheet.ws.doc.default_answer}
        fallback={typeDef.default_answer}
        allowDefault
        defaultLabel={hu.editor.answer.sheetDefaultOption}
        onchange={(v) => sheet.setDefaultAnswer(v)}
      />
    </div>
  </div>
</section>

<HeaderDialog open={headerOpen} onclose={() => (headerOpen = false)} />
