<!--
  The printed header of the sheet (SPEC §5.3, ADR-018): drawn generically from the effective header layout (the
  sheet's own, else its document type's), so the editor shows what the PDF prints — for every document type.
  Solution sheets get a "Modellmegoldás" title instead of the blanks.
-->
<script lang="ts">
  import type { Worksheet } from "../bindings/Worksheet";
  import { hu } from "../i18n/hu";
  import { effectiveLayout } from "../settings/header-logic";
  import type { HeaderCtx } from "../settings/header-view";
  import HeaderView from "../settings/HeaderView.svelte";
  import { printPrefs } from "../state/print-prefs.svelte";
  import { totalPoints } from "./sheet-logic";

  interface Props {
    ws: Worksheet;
    /** Version label ("A", "B" …); `null` while there is a single version. */
    label: string | null;
    /** Index of the version shown (for the point total). */
    group: number;
    solutions?: boolean;
  }

  let { ws, label, group, solutions = false }: Props = $props();

  const p = hu.editor.paper;
  const prefs = $derived(printPrefs.prefs);
  const layout = $derived(effectiveLayout(ws.doc.header_layout, prefs, ws.doc_type));
  const items = $derived(ws.doc.groups[group]?.items ?? []);
  const ctx: HeaderCtx = $derived({
    title: ws.title,
    subtitle: ws.doc.subtitle,
    date: ws.doc.date,
    group: label,
    total: totalPoints(items),
    timeMinutes: prefs.time_minutes,
    school: prefs.school_name,
    teacher: prefs.teacher_name,
    tasks: items.map((it, i) => ({ number: i + 1, points: it.points ?? null })),
  });
</script>

<div class="hm-paper-header">
  <HeaderView {layout} {ctx} fontPt={prefs.font_size_pt} solutionsTitle={solutions ? p.solutionsTitle(label) : null} />
</div>
