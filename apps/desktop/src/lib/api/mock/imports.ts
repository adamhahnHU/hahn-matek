/**
 * Mock importers ("Bemutató mód"). In the mock the *file name* plays the role of the path, so the whole dialog
 * (preview → duplicate choice → progress → summary) can be demonstrated in a plain browser.
 */
import type { DuplicatePolicy } from "../../bindings/DuplicatePolicy";
import type { ImportSummary } from "../../bindings/ImportSummary";
import type { PackPreview } from "../../bindings/PackPreview";
import type { WordImportResult } from "../../bindings/WordImportResult";
import { emitMockEvent } from "../transport";
import { md } from "./bank";
import type { Handlers } from "./index";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const TOTAL = 140;
const DUPLICATES = 8;

function previewOf(name: string): PackPreview {
  if (/rossz|bad/i.test(name))
    throw {
      code: "pack_rejected",
      message_hu: "Ez a fájl nem feladatcsomag, vagy sérült.",
    };
  return {
    pack_id: "sokszinu-mat-10-feladatok",
    source_title: "Sokszínű Matematika 10. — feladatgyűjtemény",
    source_is_new: true,
    problem_count: TOTAL,
    new_count: TOTAL - DUPLICATES,
    duplicate_count: DUPLICATES,
    invalid: [[57, "A feladat szövege hiányzik."]],
  };
}

async function runImport(policy: DuplicatePolicy): Promise<ImportSummary> {
  const steps = 6;
  for (let i = 1; i <= steps; i++) {
    await sleep(220);
    emitMockEvent("import_progress", {
      done: Math.round((TOTAL * i) / steps),
      total: TOTAL,
    });
  }
  const inserted = policy === "keep_both" ? TOTAL - 1 : TOTAL - DUPLICATES - 1;
  const updated = policy === "update" ? DUPLICATES : 0;
  const skipped = policy === "skip" ? DUPLICATES : 0;
  return {
    source_id: "sokszinu-mat-10",
    inserted,
    updated,
    skipped_duplicates: Array.from(
      { length: skipped },
      (_, i) => [i + 3, 1000 + i] as [number, number],
    ),
    kept_local: [],
    invalid: [[57, "A feladat szövege hiányzik."]],
    warnings: [],
    summary_hu: `${inserted} új feladat betöltve${updated ? `, ${updated} frissítve` : ""}${skipped ? ` (${skipped} már szerepelt a bankban)` : ""}`,
  };
}

function staged(name: string): WordImportResult {
  return {
    file_name: name,
    warnings_hu: ["A fájl fejlécét és láblécét kihagytuk."],
    review: {
      status: "reviewed",
      ai_calls: 1,
      notes_hu: [
        "A mesterséges intelligencia összevont 2 szétszakadt részt 1 feladattá.",
        "1 képet a program valószínűleg maga is meg tudna rajzolni; ezek egyelőre képként maradtak.",
      ],
    },
    problems: [
      {
        label: "1.",
        topic_path: ["Másodfokú egyenletek és egyenlőtlenségek", "Gyakorló feladatok"],
        content_doc: md(
          "Oldd meg a valós számok halmazán: $x^2 - 5x + 6 = 0$.",
        ),
        solution_doc: md("$x_1 = 2$ és $x_2 = 3$."),
        diagrams: [],
        points: 4,
        warnings_hu: [],
        exam_ref: {
          raw: "3/050528/7.)",
          code: "050528",
          number: 7,
          candidates: [
            {
              paper: {
                id: "erettsegi-2005-majus-kozep-0528",
                title: "Érettségi 2005. május 28. – Középszint",
                year: 2005,
                session: "majus",
                level: "kozep",
                variant: "fo",
                variant_no: 2,
                date: "2005-05-28",
                problems: 18,
              },
              confidence: 95,
              listed: true,
            },
          ],
        },
      },
      {
        label: "2. feladat",
        topic_path: ["Másodfokú egyenletek és egyenlőtlenségek", "Gyakorló feladatok"],
        content_doc: md(
          "Egy téglalap két oldalának aránya $3 : 5$, kerülete $48 \\text{ cm}$. Mekkora a területe?",
        ),
        solution_doc: null,
        diagrams: [],
        points: 5,
        warnings_hu: [
          "Ezt a képletet nem sikerült beolvasni – érdemes újraírni.",
        ],
      },
      {
        label: "3.",
        topic_path: ["Oszthatóság"],
        content_doc: md(
          "Ábrázold a $f(x) = |x - 2| + 1$ függvényt, és add meg az értékkészletét!",
        ),
        solution_doc: null,
        diagrams: [
          {
            kind: "asset",
            id: "imp-fig-1",
            path: "import/regi-dolgozat-1.png",
            mime: "image/png",
            alt_hu: "Beolvasott ábra",
            width_mm: 60,
          },
        ],
        points: 6,
        warnings_hu: ["Egy beolvasott képet ábraként csatoltunk a feladathoz."],
        review_hu: [
          "Ezt a feladatot 2 szétszakadt részből vontuk össze.",
          "Az egyik kép valószínűleg megrajzolható a programmal is (koordináta-rendszer); egyelőre képként maradt.",
        ],
        figure_hints: [{ figure_id: "imp-fig-1", native_kind: "coordinate" }],
      },
      {
        label: "4.",
        content_doc: md(
          "Egy dobozban 5 piros és 3 kék golyó van. Kettőt húzunk visszatevés nélkül. Mennyi a valószínűsége, hogy mindkettő piros?",
        ),
        solution_doc: null,
        diagrams: [],
        points: 4,
        warnings_hu: [],
        exam_ref: {
          raw: "4/0505/12.)",
          code: "0505",
          number: 12,
          candidates: [
            {
              paper: {
                id: "erettsegi-2005-majus-kozep-0510",
                title: "Érettségi 2005. május 10. – Középszint",
                year: 2005,
                session: "majus",
                level: "kozep",
                variant: "fo",
                variant_no: 1,
                date: "2005-05-10",
                problems: 18,
              },
              confidence: 60,
              listed: true,
            },
            {
              paper: {
                id: "erettsegi-2005-majus-kozep-0528",
                title: "Érettségi 2005. május 28. – Középszint",
                year: 2005,
                session: "majus",
                level: "kozep",
                variant: "fo",
                variant_no: 2,
                date: "2005-05-28",
                problems: 18,
              },
              confidence: 55,
              listed: true,
            },
          ],
        },
      },
    ],
  };
}

export const importHandlers: Handlers = {
  preview_pack: (args) => previewOf(String(args["path"] ?? "")),
  preview_pack_bytes: (args) => previewOf(String(args["file_name"] ?? "")),
  import_pack: (args) =>
    runImport((args["on_duplicate"] as DuplicatePolicy | undefined) ?? "skip"),
  import_pack_bytes: (args) =>
    runImport((args["on_duplicate"] as DuplicatePolicy | undefined) ?? "skip"),
  import_word: (args) => {
    const name = String(args["path"] ?? "dolgozat.docx");
    if (/\.doc$/i.test(name) && /nincsword/i.test(name))
      throw { code: "word_not_installed" };
    return staged(name);
  },
  import_word_bytes: (args) =>
    staged(String(args["file_name"] ?? "dolgozat.docx")),
};
