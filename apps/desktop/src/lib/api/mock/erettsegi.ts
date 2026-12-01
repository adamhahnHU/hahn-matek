/** Mock Érettségi PDF import (ADR-020): a short demo draft with official scoring guides (no network, no PDF). */
import type { DraftTask } from "../../bindings/DraftTask";
import type { ExamDraft } from "../../bindings/ExamDraft";
import type { GuideRow } from "../../bindings/GuideRow";
import type { ImportSummary } from "../../bindings/ImportSummary";
import { md } from "./bank";
import type { Handlers } from "./index";

const row = (content_md: string, points: number, note_md: string | null = null, unit_break = false, points_text?: string): GuideRow => ({
  content_md,
  points,
  points_text: points_text ?? `${points} pont`,
  note_md,
  unit_break,
});

function task(number: number, part: DraftTask["exam_part"], statement: string, points: number, extra: Partial<DraftTask>): DraftTask {
  return {
    number,
    exam_part: part,
    statement_md: statement,
    content_doc: md(statement),
    points,
    part_points: [],
    answer_labels: [],
    figures: [],
    scoring_guide: null,
    temakor_fo: "szamelmelet_algebra",
    temakor_al: null,
    evfolyam: 11,
    nehezseg: 2,
    checks: [{ ok: true, message_hu: "A pontszámok egyeznek a hivatalos megoldással." }],
    skip: false,
    ...extra,
  };
}

export function demoDraft(): ExamDraft {
  return {
    meta: { exam_year: 2026, exam_session: "majus", exam_level: "kozep" },
    grading_notes_md:
      "**Formai előírások:**\n\n1. Kérjük, hogy a dolgozatot a vizsgázó által használt színűtől eltérő színű tollal, olvashatóan javítsa ki.\n2. A feladatok mellett található szürke téglalapok közül az elsőben a feladatra adható maximális pontszám van.",
    has_guide: true,
    warnings_hu: [],
    model: "bemutató",
    input_tokens: 0,
    output_tokens: 0,
    tasks: [
      task(3, "I.", "Egy derékszögű háromszög átfogója $50\\text{ cm}$, az egyik befogója $14\\text{ cm}$ hosszú. Határozza meg a másik befogó hosszát!", 2, {
        temakor_fo: "geometria",
        temakor_al: "Pitagorasz-tétel",
        evfolyam: 9,
        nehezseg: 1,
        answer_labels: ["A másik befogó hossza: … cm"],
        scoring_guide: {
          parts: [{ label: null, total_points: 2, solutions: [{ title: null, rows: [row("A másik befogó hossza $\\left(\\sqrt{50^2 - 14^2} =\\right)\\ 48\\text{ cm}$.", 2)], remarks_md: [] }] }],
          notes_md: [],
        },
      }),
      task(13, "II/A.", "a) Oldja meg az alábbi egyenletet a valós számok halmazán!\n\n$$(x+3)^2 + 2(x+3) = 80$$\n\nb) Két pozitív szám összege 15. Határozza meg ezt a két számot!", 11, {
        part_points: [
          { label: "a)", points: 5 },
          { label: "b)", points: 6 },
        ],
        temakor_al: "Másodfokú egyenletek és egyenlőtlenségek",
        nehezseg: 2,
        scoring_guide: {
          parts: [
            {
              label: "a)",
              total_points: 5,
              solutions: [
                { title: "első megoldás", rows: [row("Elvégezve a négyzetre emelést: $x^2 + 6x + 9 + 2(x+3) = 80$.", 1), row("Nullára rendezve: $x^2 + 8x - 65 = 0$.", 1), row("$x = 5$ vagy $x = -13$.", 2), row("Ellenőrzés behelyettesítéssel vagy ekvivalens átalakításokra hivatkozással.", 1, null, true)], remarks_md: [] },
                { title: "második megoldás", rows: [row("Vezessük be az $a = x + 3$ új ismeretlent.", 1), row("$a = 8$ vagy $a = -10$", 2), row("$x = 5$, illetve $x = -13$.", 1, "Ez a pont akkor is jár, ha a vizsgázó csak az egyik gyököt adja meg helyesen."), row("Ellenőrzés.", 1, null, true)], remarks_md: [] },
              ],
            },
            {
              label: "b)",
              total_points: 6,
              solutions: [{ title: null, rows: [row("Legyen a kisebb szám $a$, a nagyobb $15 - a$.", 1), row("$3a + 2(15 - a) = 3(15 - a) - 2a$", 2), row("$a = 2{,}5$, a nagyobb szám $12{,}5$.", 2, null, false, "1-1 pont")], remarks_md: ["Ha a vizsgázó próbálgatással jut el a helyes eredményhez, és azt ellenőrzi, akkor teljes pontszámot kapjon."] }],
            },
          ],
          notes_md: [],
        },
        checks: [{ ok: false, message_hu: "A(z) b) rész sorai 5 pontot adnak ki, az összesen 6 pont." }],
      }),
    ],
  };
}

function save(args: Record<string, unknown>): ImportSummary {
  const draft = args["draft"] as ExamDraft;
  const n = draft.tasks.filter((t) => !t.skip).length;
  return {
    source_id: `erettsegi-${draft.meta.exam_year}-${draft.meta.exam_session}-${draft.meta.exam_level}`,
    inserted: n,
    updated: 0,
    skipped_duplicates: [],
    kept_local: [],
    invalid: [],
    warnings: [],
    summary_hu: `${n} új feladat betöltve`,
  };
}

export const erettsegiHandlers: Handlers = {
  erettsegi_analyze: async () => {
    await new Promise((r) => setTimeout(r, 600));
    return demoDraft();
  },
  erettsegi_save: (args) => save(args),
  source_grading_notes: () => demoDraft().grading_notes_md,
};
