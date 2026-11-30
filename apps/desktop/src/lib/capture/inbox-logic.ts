/** Pure helpers for Beérkezett fotók (grouping, status chips, review drafts). No DOM, unit-tested. */
import type { Figure } from "../bindings/Figure";
import type { InboxJob } from "../bindings/InboxJob";
import type { ProblemInput } from "../bindings/ProblemInput";
import type { SheetItem } from "../bindings/SheetItem";
import type { Szint } from "../bindings/Szint";
import type { TemakorFo } from "../bindings/TemakorFo";
import type { Tipus } from "../bindings/Tipus";
import type { JsonValue } from "../bindings/serde_json/JsonValue";
import { emptyDoc, isDocEmpty, newId, plain } from "../editor/sheet-logic";

/** Chip key: the backend status, plus "waiting" for a photo that needs internet or an AI key. */
export type ChipKey = InboxJob["status"] | "waiting";

export function isWaiting(job: InboxJob): boolean {
  return (job.status === "received" || job.status === "preprocessed") && (job.waiting_reason != null || job.error_message_hu != null);
}

/** What a waiting photo needs: the internet (retried automatically) or the teacher's AI key (Beállítások). */
export function waitingReason(job: InboxJob): "offline" | "key" | null {
  return isWaiting(job) ? (job.waiting_reason ?? "offline") : null;
}

export function chipKey(job: InboxJob): ChipKey {
  return isWaiting(job) ? "waiting" : job.status;
}

/** Jobs the teacher can still act on in the list (retry button): waiting for internet, or failed. */
export const canRetry = (job: InboxJob): boolean => isWaiting(job) || job.status === "failed";

export const awaitingReview = (job: InboxJob): boolean => job.status === "awaiting_review";

export const reviewCount = (jobs: readonly InboxJob[]): number => jobs.filter(awaitingReview).length;

export type InboxEntry = { kind: "album"; batchId: string; jobs: InboxJob[] } | { kind: "single"; job: InboxJob };

const byNewest = (a: InboxJob, b: InboxJob): number => b.received_at.localeCompare(a.received_at);

/** Albums (same `batch_id`) become one entry; everything else is a single. Newest entry first. */
export function groupJobs(jobs: readonly InboxJob[]): InboxEntry[] {
  const albums = new Map<string, InboxJob[]>();
  const entries: InboxEntry[] = [];
  for (const job of [...jobs].sort(byNewest)) {
    if (job.batch_id) {
      const existing = albums.get(job.batch_id);
      if (existing) {
        existing.push(job);
        continue;
      }
      const list = [job];
      albums.set(job.batch_id, list);
      entries.push({ kind: "album", batchId: job.batch_id, jobs: list });
    } else entries.push({ kind: "single", job });
  }
  // Inside an album the photos keep the order they were sent in.
  for (const list of albums.values()) list.reverse();
  return entries;
}

export type InboxRow = { kind: "album"; batchId: string; count: number } | { kind: "job"; job: InboxJob; inAlbum: boolean };

/** Flat rows for the virtualized list: an album header followed by its photos, singles as plain rows. */
export function flattenEntries(entries: readonly InboxEntry[]): InboxRow[] {
  const rows: InboxRow[] = [];
  for (const e of entries) {
    if (e.kind === "album") {
      rows.push({ kind: "album", batchId: e.batchId, count: e.jobs.length });
      for (const job of e.jobs) rows.push({ kind: "job", job, inAlbum: true });
    } else rows.push({ kind: "job", job: e.job, inAlbum: false });
  }
  return rows;
}

export const entryJobs = (e: InboxEntry): InboxJob[] => (e.kind === "album" ? e.jobs : [e.job]);

/** Photo files the desktop drop accepts. */
export const isImageFile = (name: string, type = ""): boolean => type.startsWith("image/") || /\.(jpe?g|png|webp|heic|heif)$/i.test(name);

// ---------------------------------------------------------------------------------------------------------------
// Review draft: the editable problem card built from the OCR result

export interface ReviewDraft {
  content_doc: JsonValue;
  figures: Figure[];
  evfolyam: number;
  szint: Szint;
  temakor_fo: TemakorFo;
  temakor_al: string;
  nehezseg: number;
  tipus: Tipus;
  points: number | null;
  source_id: string | null;
  source_ref: string;
}

export function draftFromJob(job: InboxJob): ReviewDraft {
  const o = job.ocr;
  const s = o?.suggested;
  return {
    content_doc: plain<JsonValue>(o?.statement_doc ?? emptyDoc()),
    figures: plain<Figure[]>(o?.figures ?? []),
    evfolyam: s?.evfolyam ?? 10,
    szint: s?.szint ?? "kozepszint",
    temakor_fo: s?.temakor_fo ?? "szamelmelet_algebra",
    temakor_al: s?.temakor_al ?? "",
    nehezseg: s?.nehezseg ?? 2,
    tipus: s?.tipus ?? "gyakorlo",
    points: null,
    source_id: s?.source_id ?? null,
    source_ref: s?.source_ref ?? "",
  };
}

export const draftReady = (d: ReviewDraft): boolean => !isDocEmpty(d.content_doc);

export function inputFromDraft(d: ReviewDraft): ProblemInput {
  return {
    id: null,
    evfolyam: d.evfolyam,
    szint: d.szint,
    temakor_fo: d.temakor_fo,
    temakor_al: d.temakor_al.trim() || null,
    nehezseg: d.nehezseg,
    tipus: d.tipus,
    source_id: d.source_id,
    source_ref: d.source_ref.trim() || null,
    chapter_hint: null,
    ajanlott_pontszam: d.points,
    exam_part: null,
    exam_number: null,
    official_points: null,
    cimkek: [],
    content_doc: plain<JsonValue>(d.content_doc),
    solution_doc: null,
    diagrams: plain<Figure[]>(d.figures),
  };
}

/** Sheet snapshot of a problem input (used by the mock back-end; the real one answers with `InboxCommitResult.item`). */
export function itemFromInput(input: ProblemInput, problemId: number | null, sourceLabel: string | null): SheetItem {
  return {
    id: newId(),
    origin_problem_id: problemId,
    points: input.official_points ?? input.ajanlott_pontszam,
    content_doc: plain<JsonValue>(input.content_doc),
    solution_doc: input.solution_doc == null ? null : plain<JsonValue>(input.solution_doc),
    diagrams: plain<Figure[]>(input.diagrams),
    meta: {
      evfolyam: input.evfolyam,
      szint: input.szint,
      temakor_fo: input.temakor_fo,
      temakor_al: input.temakor_al,
      nehezseg: input.nehezseg,
      source_label: sourceLabel,
    },
    pair_id: null,
    verification: null,
    answers: null,
  };
}

export function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onerror = () => reject(r.error);
    r.onload = () => {
      const url = String(r.result);
      resolve(url.slice(url.indexOf(",") + 1));
    };
    r.readAsDataURL(file);
  });
}
