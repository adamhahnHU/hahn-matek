/** Mock „Másik változat” and AI Feladatsor Összeállító ("Bemutató mód"). */
import type { ComposeRequest } from "../../bindings/ComposeRequest";
import type { ComposeResult } from "../../bindings/ComposeResult";
import type { ComposerPreset } from "../../bindings/ComposerPreset";
import type { ProblemInput } from "../../bindings/ProblemInput";
import type { SheetItem } from "../../bindings/SheetItem";
import type { SwapResult } from "../../bindings/SwapResult";
import type { VariantMode } from "../../bindings/VariantMode";
import type { VariantResult } from "../../bindings/VariantResult";
import type { JsonValue } from "../../bindings/serde_json/JsonValue";
import { itemFromProblem } from "../../editor/sheet-logic";
import { bankHandlers, mockAiKeyCount, mockDb } from "./bank";
import type { Handlers } from "./index";
import { tweakDoc } from "./sheet";

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const offline = () => typeof navigator !== "undefined" && navigator.onLine === false;
const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

let mutations = 0;

function prependText(doc: JsonValue, text: string): JsonValue {
  const copy = structuredClone(doc) as unknown as { content?: { type: string; content?: { type: string; text?: string }[] }[] };
  const first = copy.content?.find((n) => n.type === "paragraph");
  first?.content?.unshift({ type: "text", text });
  return copy as unknown as JsonValue;
}

const COUNTS: Record<ComposerPreset, number> = { beugro: 3, orai_gyakorlo: 7, temazaro: 6, erettsegi_gyakorlo: 6 };

function score(text: string, tokens: string[]): number {
  return tokens.reduce((n, t) => n + (text.includes(t) ? 1 : 0), 0);
}

export const composerHandlers: Handlers = {
  mutate_item: async (args): Promise<VariantResult> => {
    if (offline()) throw { code: "ai_offline" };
    if (mockAiKeyCount() === 0) throw { code: "ai_key_missing" };
    await sleep(900);
    const item = args["item"] as SheetItem;
    const mode = args["mode"] as VariantMode;
    mutations++;
    const hasRaster = item.diagrams.some((f) => f.kind === "asset");
    const hasParametric = item.diagrams.some((f) => f.kind === "parametric");
    let content = tweakDoc(item.content_doc, mutations);
    if (mode === "story_and_numbers") content = prependText(content, "A szomszéd osztályban ugyanez a helyzet: ");
    const check = mutations % 3 === 0;
    return {
      item: {
        ...structuredClone(item),
        content_doc: content,
        solution_doc: null,
        verification: check
          ? { status: "manual_check", reasons_hu: ["Az új számokkal a megoldás nem lett szép egész szám.", "Érdemes végigszámolni a feladatot."], attempts: 3, family: "generic" }
          : { status: "verified", reasons_hu: [], attempts: 1, family: "generic" },
      },
      diagrams_updated: hasParametric,
      static_figure_warning: hasRaster,
    };
  },
  save_item_to_bank: (args) => {
    const item = args["item"] as SheetItem;
    const input: ProblemInput = {
      id: null,
      evfolyam: item.meta.evfolyam,
      szint: item.meta.szint,
      temakor_fo: item.meta.temakor_fo,
      temakor_al: item.meta.temakor_al,
      nehezseg: item.meta.nehezseg,
      tipus: "gyakorlo",
      source_id: (args["source_id"] as string | undefined) ?? "sajat-feladatok",
      source_ref: null,
      chapter_hint: null,
      ajanlott_pontszam: item.points,
      exam_part: null,
      exam_number: null,
      official_points: null,
      cimkek: ["Változat"],
      content_doc: item.content_doc,
      solution_doc: item.solution_doc,
      diagrams: item.diagrams,
    };
    return bankHandlers["save_problem"]!({ input });
  },

  compose_worksheet: async (args): Promise<ComposeResult> => {
    const req = args["request"] as ComposeRequest;
    if (offline()) throw { code: "ai_offline" };
    if (mockAiKeyCount() === 0) throw { code: "ai_key_missing" };
    await sleep(1200);
    const text = fold(req.request_hu);
    const tokens = text.split(/[^a-z0-9]+/).filter((t) => t.length >= 5);
    const all = [...mockDb.problems.values()].filter((p) => p.id < 2000 || p.id >= 3000);
    const scored = all
      .map((p) => ({ p, s: score(fold(`${p.plain_text} ${p.temakor_al ?? ""} ${p.chapter_hint ?? ""}`), tokens) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s || a.p.nehezseg - b.p.nehezseg);
    if (scored.length === 0 && !req.preset) throw { code: "composer_no_match" };
    const candidates = scored.length ? scored.map((x) => x.p) : all;
    const wanted = Number(/(\d+)\s*(db|feladat)/.exec(text)?.[1]) || (req.preset ? COUNTS[req.preset] : 5);
    const n = Math.min(Math.max(1, wanted), candidates.length);
    const picked = candidates.slice(0, n).sort((a, b) => a.nehezseg - b.nehezseg);
    const pool = candidates.slice(n, n + 8).map((p) => p.id);
    const temazaro = req.preset === "temazaro" || /t[eé]mazar|dolgozat/.test(text);
    return {
      suggested_title: req.preset === "beugro" ? "Beugró" : temazaro ? "Témazáró dolgozat" : "Órai gyakorló feladatsor",
      document_type: temazaro ? "temazaro" : "gyakorlo",
      items: picked.map(itemFromProblem),
      selected_ids: picked.map((p) => p.id),
      backup_pool_ids: pool,
      note_hu: scored.length
        ? `A kérésed alapján ${n} feladatot válogattam, a könnyebbtől a nehezebb felé. ${pool.length ? "Ha valamelyik nem tetszik, cseréld hasonlóra." : ""}`.trim()
        : "A kérésedhez pontosan illő feladatot nem találtam, ezért a Feladatbank vegyes feladataiból válogattam.",
    };
  },
  composer_swap: (args): SwapResult => {
    const used = new Set(args["used_ids"] as number[]);
    const pool = (args["backup_pool_ids"] as number[]).slice();
    while (pool.length) {
      const id = pool.shift()!;
      const p = mockDb.problems.get(id);
      if (p && !used.has(id)) return { item: itemFromProblem(p), backup_pool_ids: pool };
    }
    return { item: null, backup_pool_ids: [] };
  },
};
