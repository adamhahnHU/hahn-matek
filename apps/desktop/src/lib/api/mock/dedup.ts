/**
 * Mock duplicate detection and merges (ADR-024 §3–5) for "Bemutató mód". A simplified mirror of `hm_store::dedup`:
 * the exam key and identical folded text are the only signals, and the completeness order is the same field order.
 * Seeds one teacher copy of an Érettségi problem so the review list has something to show.
 */
import type { DuplicateMatch } from "../../bindings/DuplicateMatch";
import type { DuplicatePair } from "../../bindings/DuplicatePair";
import type { DuplicateSignal } from "../../bindings/DuplicateSignal";
import type { FullerReason } from "../../bindings/FullerReason";
import type { MergedVariant } from "../../bindings/MergedVariant";
import type { MergePreview } from "../../bindings/MergePreview";
import type { MergeRequest } from "../../bindings/MergeRequest";
import type { Problem } from "../../bindings/Problem";
import type { ProblemInput } from "../../bindings/ProblemInput";
import { md, mockDb, toCard } from "./bank";
import type { Handlers } from "./index";

const db = mockDb;

interface Absorbed {
  tags: string[];
  chapter_hint: string | null;
  figures: string[];
}
const merges = new Map<
  number,
  {
    canonical: number;
    absorbed: Absorbed;
    subset_part: string | null;
    merged_at: string;
  }
>();
const dismissed = new Set<string>();
const pairKey = (a: number, b: number) => `${Math.min(a, b)}-${Math.max(a, b)}`;

// The teacher's retyped copy of 2011. május I/7 on one of his own sheets.
const COPY_ID = 1901;
{
  const orig = db.problems.get(1102);
  if (orig && !db.problems.has(COPY_ID)) {
    db.problems.set(COPY_ID, {
      ...structuredClone(orig),
      id: COPY_ID,
      uuid: "00000000-0000-7000-8000-000000001901",
      source_id: "sajat-feladatok",
      source: {
        id: "sajat-feladatok",
        short_label: "Saját",
        kind: "own",
        exam_year: null,
        exam_session: null,
        exam_level: null,
      },
      source_ref: "2/1105/7.)",
      exam_paper: "erettsegi-2011-majus-kozep",
      exam_part: null,
      official_points: null,
      ajanlott_pontszam: 2,
      tipus: "temazaro",
      chapter_hint: "Logaritmus – ismétlés",
      cimkek: ["11.B", "dolgozat"],
      content_doc: md("Adja meg a $\\log_3 81$ kifejezés értékét!"),
      solution_doc: null,
      created_at: "2026-11-29T08:00:00Z",
      updated_at: "2026-11-29T08:00:00Z",
    });
  }
}

const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, " ")
    .trim();

function paperOf(p: {
  exam_paper?: string | null;
  source_id: string | null;
}): string | null {
  if (p.exam_paper) return p.exam_paper;
  const s = db.sources.find((x) => x.id === p.source_id);
  return s?.kind === "erettsegi" ? s.id : null;
}

type Facts = Pick<
  Problem,
  | "scoring_guide"
  | "solution_origin"
  | "solution_doc"
  | "diagrams"
  | "official_points"
  | "plain_text"
> & { id: number | null };

/** `> 0`: `a` is fuller. Same field order as `hm_store::dedup::fuller`. */
function fuller(a: Facts, b: Facts): [number, FullerReason] {
  const steps: [number, FullerReason][] = [
    [Number(!!a.scoring_guide) - Number(!!b.scoring_guide), "scoring_guide"],
    [
      Number(a.solution_origin === "official") -
        Number(b.solution_origin === "official"),
      "official_solution",
    ],
    [
      Number(a.solution_doc != null) - Number(b.solution_doc != null),
      "has_solution",
    ],
    [
      a.diagrams.filter((f) => f.kind === "parametric").length -
        b.diagrams.filter((f) => f.kind === "parametric").length,
      "more_parametric_figures",
    ],
    [a.diagrams.length - b.diagrams.length, "more_figures"],
    [
      Number(a.official_points != null) - Number(b.official_points != null),
      "official_points",
    ],
    [fold(a.plain_text).length - fold(b.plain_text).length, "longer_statement"],
  ];
  const hit = steps.find(([d]) => d !== 0);
  if (hit) return hit;
  const older = a.id == null ? -1 : b.id == null ? 1 : b.id - a.id;
  return [older, "older"];
}

function matches(
  probe: Facts & {
    exam_paper?: string | null;
    source_id: string | null;
    exam_number: number | null;
  },
): DuplicateMatch[] {
  const out: DuplicateMatch[] = [];
  const paper = paperOf(probe);
  const text = fold(probe.plain_text);
  for (const p of db.problems.values()) {
    if (p.id === probe.id || p.merged_into != null) continue;
    if (probe.id != null && dismissed.has(pairKey(probe.id, p.id))) continue;
    const signals: DuplicateSignal[] = [];
    if (
      paper &&
      probe.exam_number != null &&
      paperOf(p) === paper &&
      p.exam_number === probe.exam_number
    )
      signals.push("exam_key");
    if (text && fold(p.plain_text) === text) signals.push("content_hash");
    if (!signals.length) continue;
    const [ord, reason] = fuller(p, probe);
    out.push({
      problem_id: p.id,
      signals,
      similarity: signals.includes("content_hash") ? 100 : 60,
      existing_is_fuller: ord > 0,
      reason,
      automatic: signals.length === 2,
    });
  }
  return out;
}

function plain(input: ProblemInput): string {
  const walk = (n: unknown): string => {
    if (!n || typeof n !== "object") return "";
    const o = n as {
      text?: string;
      attrs?: { latex?: string };
      content?: unknown[];
    };
    return [
      o.text ?? "",
      o.attrs?.latex ?? "",
      ...(o.content ?? []).map(walk),
    ].join(" ");
  };
  return walk(input.content_doc);
}

function get(id: number): Problem {
  const p = db.problems.get(id);
  if (!p) throw { code: "not_found" };
  return p;
}

function preview(a: number, b: number): MergePreview {
  const [pa, pb] = [get(a), get(b)];
  const [ord, reason] = fuller(pa, pb);
  const [keep, other] = ord < 0 ? [pb, pa] : [pa, pb];
  const have = new Set(keep.cimkek.map((t) => t.toLowerCase()));
  return {
    keep_id: keep.id,
    other_id: other.id,
    reason,
    tags: other.cimkek.filter((t) => !have.has(t.toLowerCase())),
    chapter_hint: keep.chapter_hint == null ? other.chapter_hint : null,
    figures: keep.diagrams.length === 0 ? other.diagrams.length : 0,
  };
}

export const dedupHandlers: Handlers = {
  find_duplicates: (args) => {
    const input = args["input"] as ProblemInput;
    return matches({ ...input, id: input.id, plain_text: plain(input) });
  },
  problem_duplicates: (args) => {
    const p = get(args["id"] as number);
    return p.merged_into != null ? [] : matches(p);
  },
  find_all_duplicates: (): DuplicatePair[] => {
    const pairs: DuplicatePair[] = [];
    for (const p of db.problems.values()) {
      if (p.merged_into != null) continue;
      for (const m of matches(p)) {
        if (m.problem_id < p.id) continue;
        const [keep_id, other_id] = m.existing_is_fuller
          ? [m.problem_id, p.id]
          : [p.id, m.problem_id];
        pairs.push({
          keep_id,
          other_id,
          signals: m.signals,
          similarity: m.similarity,
          reason: m.reason,
          automatic: m.automatic,
        });
      }
    }
    return pairs;
  },
  merge_preview: (args) => preview(args["a"] as number, args["b"] as number),
  merge_problems: (args) => {
    const r = args["request"] as MergeRequest;
    const [keep, other] = [get(r.canonical_id), get(r.merged_id)];
    if (keep.merged_into != null || other.merged_into != null)
      throw { code: "invalid_input", field: "merged_id" };
    const pv = preview(keep.id, other.id);
    const absorbed: Absorbed = { tags: [], chapter_hint: null, figures: [] };
    if (r.absorb_tags) {
      const have = new Set(keep.cimkek.map((t) => t.toLowerCase()));
      absorbed.tags = other.cimkek.filter((t) => !have.has(t.toLowerCase()));
      keep.cimkek = [...keep.cimkek, ...absorbed.tags].sort((a, b) =>
        a.localeCompare(b, "hu"),
      );
    }
    if (
      r.absorb_chapter_hint &&
      keep.chapter_hint == null &&
      other.chapter_hint
    ) {
      keep.chapter_hint = absorbed.chapter_hint = other.chapter_hint;
    }
    if (r.absorb_figures && pv.figures > 0) {
      absorbed.figures = other.diagrams.map((f) => f.id);
      keep.diagrams = structuredClone(other.diagrams);
    }
    other.merged_into = keep.id;
    merges.set(other.id, {
      canonical: keep.id,
      absorbed,
      subset_part: r.subset_part ?? null,
      merged_at: new Date().toISOString(),
    });
    return keep;
  },
  split_merge: (args) => {
    const id = args["id"] as number;
    const m = merges.get(id);
    if (!m) throw { code: "not_found" };
    const keep = get(m.canonical);
    const gone = new Set(m.absorbed.tags.map((t) => t.toLowerCase()));
    keep.cimkek = keep.cimkek.filter((t) => !gone.has(t.toLowerCase()));
    if (
      m.absorbed.chapter_hint &&
      keep.chapter_hint === m.absorbed.chapter_hint
    )
      keep.chapter_hint = null;
    keep.diagrams = keep.diagrams.filter(
      (f) => !m.absorbed.figures.includes(f.id),
    );
    delete get(id).merged_into;
    merges.delete(id);
    return null;
  },
  dismiss_duplicate: (args) => {
    dismissed.add(pairKey(args["a"] as number, args["b"] as number));
    return null;
  },
  merged_variants: (args): MergedVariant[] => {
    const id = args["id"] as number;
    return [...merges.entries()]
      .filter(([, m]) => m.canonical === id)
      .map(([mid, m]) => ({
        card: toCard(db, get(mid)),
        subset_part: m.subset_part,
        merged_at: m.merged_at,
      }));
  },
};
