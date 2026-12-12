/**
 * Mock Telegram bridge + Beérkezett fotók ("Bemutató mód"). Pairing completes by itself a few seconds after the
 * code is shown so the whole wizard can be demonstrated; inbox jobs advance on timers and emit `inbox_changed`.
 */
import type { FigureListenStatus } from "../../bindings/FigureListenStatus";
import type { InboxCommitResult } from "../../bindings/InboxCommitResult";
import type { InboxJob } from "../../bindings/InboxJob";
import type { PairingInfo } from "../../bindings/PairingInfo";
import type { ProblemInput } from "../../bindings/ProblemInput";
import type { TelegramStatus } from "../../bindings/TelegramStatus";
import { itemFromInput } from "../../capture/inbox-logic";
import { emitMockEvent } from "../transport";
import { bankHandlers, md } from "./bank";
import type { Handlers } from "./index";

const offline = () => typeof navigator !== "undefined" && navigator.onLine === false;
const now = (minutesAgo = 0) => new Date(Date.now() - minutesAgo * 60_000).toISOString();

let status: TelegramStatus = {
  token_configured: false,
  bot_username: null,
  paired_user_id: null,
  paired_name: null,
  polling: "stopped",
  pairing_pending: false,
};
let pairTimer: ReturnType<typeof setTimeout> | undefined;

function publish(next: Partial<TelegramStatus>): TelegramStatus {
  status = { ...status, ...next };
  emitMockEvent("telegram_status", structuredClone(status));
  return status;
}

/** A small, valid-looking QR stand-in: finder squares plus a deterministic module pattern. */
function fakeQr(seed: string): string {
  const n = 25;
  let h = 7;
  for (const c of seed) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const cells: string[] = [];
  const finder = (x: number, y: number) => x < 8 && y < 8 || x > n - 9 && y < 8 || x < 8 && y > n - 9;
  for (let y = 0; y < n; y++) {
    for (let x = 0; x < n; x++) {
      if (finder(x, y)) continue;
      h = (h * 1103515245 + 12345) >>> 0;
      if ((h >>> 16) & 1) cells.push(`<rect x="${x}" y="${y}" width="1" height="1"/>`);
    }
  }
  const eye = (x: number, y: number) =>
    `<rect x="${x}" y="${y}" width="7" height="7"/><rect x="${x + 1}" y="${y + 1}" width="5" height="5" fill="#fff"/><rect x="${x + 2}" y="${y + 2}" width="3" height="3"/>`;
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-2 -2 ${n + 4} ${n + 4}" shape-rendering="crispEdges">` +
    `<rect x="-2" y="-2" width="${n + 4}" height="${n + 4}" fill="#fff"/><g fill="#000">${cells.join("")}${eye(0, 0)}${eye(n - 7, 0)}${eye(0, n - 7)}</g></svg>`
  );
}

// ------------------------------------------------------------------------------------------------ inbox data

const triangleDoc = () =>
  md(
    "Egy háromszög két oldala $7 \\text{ cm}$ és $9 \\text{ cm}$, az általuk bezárt szög $60°$. Számítsd ki a háromszög harmadik oldalát és a területét!",
  );

const OCR_BASE = {
  statement_doc: triangleDoc(),
  figures: [],
  suggested: { evfolyam: 10, szint: "kozepszint", temakor_fo: "geometria", temakor_al: "Háromszögek, koszinusztétel", nehezseg: 3, tipus: "gyakorlo", source_id: "sokszinu-mat-11", source_ref: "84/3" },
  confidence: 0.91,
  notation_warnings: ["A tizedesvesszőt (3,5) használd tizedespont helyett — átírtuk.", "A „tan” jelölését „tg”-re javítottuk."],
} as const;

let jobs: InboxJob[] = [
  {
    job_id: "job-album-1",
    source: "telegram_bot",
    batch_id: "album-77",
    received_at: now(12),
    teacher_hint: "9.B témazáró, 3. feladat",
    raw_image_path: "inbox/album-77-1.jpg",
    enhanced_image_path: "inbox/album-77-1-enh.jpg",
    status: "awaiting_review",
    ocr: structuredClone(OCR_BASE) as unknown as InboxJob["ocr"],
    error_message_hu: null,
    waiting_reason: null,
  },
  {
    job_id: "job-album-2",
    source: "telegram_bot",
    batch_id: "album-77",
    received_at: now(12),
    teacher_hint: "9.B témazáró, 3. feladat",
    raw_image_path: "inbox/album-77-2.jpg",
    enhanced_image_path: "inbox/album-77-2-enh.jpg",
    status: "awaiting_review",
    ocr: {
      ...(structuredClone(OCR_BASE) as unknown as NonNullable<InboxJob["ocr"]>),
      statement_doc: md("Egy derékszögű háromszög átfogója $13 \\text{ cm}$, egyik befogója $5 \\text{ cm}$. Mekkora a másik befogó?"),
      confidence: 0.64,
      notation_warnings: [],
    },
    error_message_hu: null,
    waiting_reason: null,
  },
  {
    job_id: "job-single-1",
    source: "desktop_file_drop",
    batch_id: null,
    received_at: now(95),
    teacher_hint: null,
    raw_image_path: "inbox/foto-3.jpg",
    enhanced_image_path: null,
    status: "awaiting_review",
    ocr: {
      ...(structuredClone(OCR_BASE) as unknown as NonNullable<InboxJob["ocr"]>),
      suggested: { evfolyam: null, szint: null, temakor_fo: null, temakor_al: null, nehezseg: null, tipus: null, source_id: null, source_ref: null },
      confidence: 0.82,
      notation_warnings: [],
    },
    error_message_hu: null,
    waiting_reason: null,
  },
  {
    job_id: "job-wait-1",
    source: "telegram_bot",
    batch_id: null,
    received_at: now(240),
    teacher_hint: "órai plusz feladat",
    raw_image_path: "inbox/foto-4.jpg",
    enhanced_image_path: null,
    status: "preprocessed",
    ocr: null,
    error_message_hu: "A felismeréshez internet kell. A fotó megvan, később feldolgozzuk.",
    waiting_reason: "offline",
  },
  {
    job_id: "job-wait-key",
    source: "desktop_file_drop",
    batch_id: null,
    received_at: now(300),
    teacher_hint: null,
    raw_image_path: "inbox/foto-4.jpg",
    enhanced_image_path: null,
    status: "preprocessed",
    ocr: null,
    error_message_hu: "Feldolgozom, amint megadod a mesterséges intelligencia kulcsát a Beállításokban.",
    waiting_reason: "key",
  },
  {
    job_id: "job-failed-1",
    source: "telegram_bot",
    batch_id: null,
    received_at: now(1500),
    teacher_hint: null,
    raw_image_path: "inbox/foto-5.jpg",
    enhanced_image_path: null,
    status: "failed",
    ocr: null,
    error_message_hu: "A fotón nem találtunk olvasható szöveget. Próbáld élesebben, jobb fényben lefotózni.",
    waiting_reason: null,
  },
];

const changed = () => emitMockEvent("inbox_changed", null);
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function find(id: string): InboxJob {
  const j = jobs.find((x) => x.job_id === id);
  if (!j) throw { code: "not_found" };
  return j;
}

function finishOcr(id: string): void {
  const j = jobs.find((x) => x.job_id === id);
  if (!j || j.status !== "ocr_running") return;
  j.status = "awaiting_review";
  j.ocr = structuredClone(OCR_BASE) as unknown as InboxJob["ocr"];
  j.error_message_hu = null;
  j.waiting_reason = null;
  changed();
}

export const captureHandlers: Handlers = {
  telegram_status: () => status,
  telegram_set_token: async (args) => {
    const token = args["token"] as string | null;
    if (token === null) {
      clearTimeout(pairTimer);
      return publish({ token_configured: false, bot_username: null, paired_user_id: null, paired_name: null, polling: "stopped", pairing_pending: false });
    }
    if (offline()) throw { code: "telegram_offline" };
    await sleep(500);
    if (!/^\d{6,}:[\w-]{20,}$/.test(token.trim())) throw { code: "telegram_invalid_token" };
    return publish({ token_configured: true, bot_username: "hahn_matek_bot", polling: "running" });
  },
  telegram_start_pairing: (): PairingInfo => {
    if (!status.token_configured) throw { code: "telegram_not_configured" };
    if (offline()) throw { code: "telegram_offline" };
    const code = String(100000 + Math.floor(Math.random() * 900000));
    const deep_link = `https://t.me/${status.bot_username}?start=${code}`;
    publish({ pairing_pending: true });
    clearTimeout(pairTimer);
    pairTimer = setTimeout(() => publish({ pairing_pending: false, paired_user_id: 481516234, paired_name: "Kovács Anna", polling: "running" }), 9000);
    return {
      code,
      deep_link,
      qr_svg: fakeQr(deep_link),
      fallback_command: `/parositas ${code}`,
      expires_at: new Date(Date.now() + 10 * 60_000).toISOString(),
    };
  },
  telegram_unpair: () => {
    clearTimeout(pairTimer);
    return publish({ paired_user_id: null, paired_name: null, pairing_pending: false });
  },

  list_inbox: (args) =>
    jobs.filter((j) => args["include_done"] === true || (j.status !== "committed" && j.status !== "discarded")).sort((a, b) => b.received_at.localeCompare(a.received_at)),
  inbox_drop_photo: (args): InboxJob => {
    const name = String(args["file_name"] ?? "foto.jpg");
    if (!/\.(jpe?g|png|webp|heic)$/i.test(name)) throw { code: "image_unreadable" };
    const job: InboxJob = {
      job_id: `job-drop-${Date.now()}`,
      source: "desktop_file_drop",
      batch_id: null,
      received_at: now(),
      teacher_hint: null,
      raw_image_path: `inbox/drop-${Date.now()}.jpg`,
      enhanced_image_path: null,
      status: offline() ? "preprocessed" : "ocr_running",
      ocr: null,
      error_message_hu: offline() ? "A felismeréshez internet kell. A fotó megvan, később feldolgozzuk." : null,
      waiting_reason: offline() ? "offline" : null,
    };
    jobs = [job, ...jobs];
    if (!offline()) setTimeout(() => finishOcr(job.job_id), 1800);
    setTimeout(changed, 0);
    return job;
  },
  inbox_retry: (args) => {
    const j = find(args["job_id"] as string);
    if (offline()) throw { code: "ai_offline" };
    j.status = "ocr_running";
    j.error_message_hu = null;
    j.waiting_reason = null;
    setTimeout(() => finishOcr(j.job_id), 1500);
    setTimeout(changed, 0);
    return j;
  },
  inbox_commit: (args): InboxCommitResult => {
    const j = find(args["job_id"] as string);
    const input = args["input"] as ProblemInput;
    let problemId: number | null = null;
    let label: string | null = null;
    if (args["save_to_bank"] === true) {
      const saved = bankHandlers["save_problem"]!({ input }) as { problem: { id: number; source: { short_label: string } | null } };
      problemId = saved.problem.id;
      label = saved.problem.source ? `${saved.problem.source.short_label}${input.source_ref ? ` • ${input.source_ref}` : ""}` : input.source_ref;
    }
    j.status = "committed";
    changed();
    return { problem_id: problemId, item: itemFromInput(input, problemId, label) };
  },
  inbox_discard: (args) => {
    find(args["job_id"] as string).status = "discarded";
    changed();
    return null;
  },
  // „Ábra fotóról”: one waiting placeholder; a picked photo is "redrawn" as a right triangle after a short pause.
  figure_listen_start: () => {
    if (claim.id) claims.delete(claim.id);
    claim.id = `claim-${Date.now()}`;
    claims.set(claim.id, { state: "waiting" });
    return { claim_id: claim.id };
  },
  figure_listen_status: (args): FigureListenStatus => claims.get(args["claim_id"] as string) ?? { state: "closed" },
  figure_listen_cancel: (args) => {
    const id = args["claim_id"] as string;
    claims.delete(id);
    if (claim.id === id) claim.id = null;
    return null;
  },
  // Bemutató mód: every picture "redraws" as the triangle below after a short pause.
  redraw_image_figure: async () => {
    await sleep(1500);
    return { spec: demoTriangle(), fallback: null };
  },
  figure_listen_photo: (args): FigureListenStatus => {
    const id = args["claim_id"] as string;
    if (claim.id !== id) throw { code: "invalid_input", field: "claim_id" };
    claim.id = null;
    claims.set(id, { state: "working" });
    setTimeout(() => {
      if (!claims.has(id)) return;
      claims.set(id, {
        state: "ready",
        fallback: null,
        figure: {
          kind: "parametric",
          id: `photo-${Date.now()}`,
          width_mm: null,
          spec: demoTriangle(),
        },
      });
    }, 1500);
    return { state: "working" };
  },
};

const claim: { id: string | null } = { id: null };
const claims = new Map<string, FigureListenStatus>();

function demoTriangle() {
  return {
    kind: "triangle" as const,
    template: "right" as const,
    sides: [3, 4, 5] as [number, number, number],
    vertex_labels: ["A", "B", "C"] as [string, string, string],
    side_labels: ["a = 3 cm", "b = 4 cm", "c"] as [string, string, string],
    angle_labels: ["α", "", ""] as [string, string, string],
    angle_arcs: [true, false, false] as [boolean, boolean, boolean],
    right_angle_mark: true,
    altitude: null,
    median: null,
    bisector: null,
    circumcircle: false,
    incircle: false,
  };
}
