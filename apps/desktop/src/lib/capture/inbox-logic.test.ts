import { describe, expect, it } from "vitest";

import type { InboxJob } from "../bindings/InboxJob";
import { canRetry, chipKey, draftFromJob, draftReady, flattenEntries, groupJobs, inputFromDraft, isImageFile, isWaiting, waitingReason, reviewCount } from "./inbox-logic";

function job(id: string, over: Partial<InboxJob> = {}): InboxJob {
  return {
    job_id: id,
    source: "telegram_bot",
    batch_id: null,
    received_at: "2026-11-29T10:00:00Z",
    teacher_hint: null,
    raw_image_path: `inbox/${id}.jpg`,
    enhanced_image_path: null,
    status: "awaiting_review",
    ocr: null,
    error_message_hu: null,
    waiting_reason: null,
    ...over,
  };
}

describe("inbox grouping", () => {
  it("groups an album by batch_id (send order inside) and orders entries newest first", () => {
    const jobs = [
      job("a1", { batch_id: "alb", received_at: "2026-11-29T10:00:00Z" }),
      job("a2", { batch_id: "alb", received_at: "2026-11-29T10:00:01Z" }),
      job("s1", { received_at: "2026-11-29T11:00:00Z" }),
      job("s0", { received_at: "2026-11-28T09:00:00Z" }),
    ];
    const g = groupJobs(jobs);
    expect(g.map((e) => e.kind)).toEqual(["single", "album", "single"]);
    const album = g[1]!;
    expect(album.kind === "album" && album.jobs.map((j) => j.job_id)).toEqual(["a1", "a2"]);
  });

  it("flattens to header + photos rows for the virtual list", () => {
    const rows = flattenEntries(groupJobs([job("a1", { batch_id: "x" }), job("a2", { batch_id: "x" }), job("s")]));
    expect(rows.filter((r) => r.kind === "job")).toHaveLength(3);
    expect(rows.find((r) => r.kind === "album")).toMatchObject({ count: 2 });
  });

  it("counts jobs awaiting review for the badge", () => {
    expect(reviewCount([job("1"), job("2", { status: "committed" }), job("3", { status: "failed" }), job("4")])).toBe(2);
  });
});

describe("status chips and retry", () => {
  it("a received/preprocessed job with a message is waiting for internet and can be retried", () => {
    const w = job("w", { status: "preprocessed", error_message_hu: "Internet kell." });
    expect(isWaiting(w)).toBe(true);
    expect(chipKey(w)).toBe("waiting");
    expect(canRetry(w)).toBe(true);
    expect(chipKey(job("ok"))).toBe("awaiting_review");
    expect(canRetry(job("ok"))).toBe(false);
    expect(canRetry(job("f", { status: "failed", error_message_hu: "x" }))).toBe(true);
  });
});

describe("waiting reason", () => {
  it("distinguishes a missing key from missing internet without reading the message text", () => {
    const base = { status: "preprocessed" as const, error_message_hu: "bármi" };
    expect(waitingReason(job("a", { ...base, waiting_reason: "key" }))).toBe("key");
    expect(waitingReason(job("b", { ...base, waiting_reason: "offline" }))).toBe("offline");
    expect(waitingReason(job("c", base))).toBe("offline");
    expect(waitingReason(job("d", { status: "failed", error_message_hu: "x" }))).toBeNull();
  });
});

describe("review draft", () => {
  it("prefills from OCR suggestions with safe defaults and builds a problem input", () => {
    const j = job("r", {
      ocr: {
        statement_doc: { type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text: "Számítsd ki!" }] }] },
        figures: [],
        suggested: { evfolyam: 11, szint: null, temakor_fo: "geometria", temakor_al: "Koszinusztétel", nehezseg: 3, tipus: null, source_id: "s1", source_ref: "84/3" },
        confidence: 0.9,
        notation_warnings: [],
      },
    });
    const d = draftFromJob(j);
    expect(d).toMatchObject({ evfolyam: 11, szint: "kozepszint", temakor_fo: "geometria", nehezseg: 3, tipus: "gyakorlo", source_id: "s1", source_ref: "84/3" });
    expect(draftReady(d)).toBe(true);
    const input = inputFromDraft({ ...d, points: 6, temakor_al: "  " });
    expect(input).toMatchObject({ id: null, ajanlott_pontszam: 6, temakor_al: null, source_ref: "84/3" });
  });

  it("an empty recognition is not ready to save", () => {
    expect(draftReady(draftFromJob(job("e")))).toBe(false);
  });
});

describe("photo files", () => {
  it("accepts images only", () => {
    expect(isImageFile("foto.JPG")).toBe(true);
    expect(isImageFile("x", "image/png")).toBe(true);
    expect(isImageFile("dolgozat.docx")).toBe(false);
  });
});
