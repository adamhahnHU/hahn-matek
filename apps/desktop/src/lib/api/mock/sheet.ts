/**
 * Mock handlers for worksheets, export and the AI pipelines ("Bemutató mód"). Owner: the editor workstream.
 * In-memory only; export returns tiny but valid PDF / .docx files so the preview and download flows are real.
 */
import type { ExportRequest } from "../../bindings/ExportRequest";
import type { ExportResult } from "../../bindings/ExportResult";
import type { PagePreview } from "../../bindings/PagePreview";
import type { PrintPrefs } from "../../bindings/PrintPrefs";
import type { GroupBResult } from "../../bindings/GroupBResult";
import type { ModelSolutionResult } from "../../bindings/ModelSolutionResult";
import type { JsonValue } from "../../bindings/serde_json/JsonValue";
import type { SheetItem } from "../../bindings/SheetItem";
import type { SolutionLevel } from "../../bindings/SolutionLevel";
import type { Worksheet } from "../../bindings/Worksheet";
import type { WorksheetSummary } from "../../bindings/WorksheetSummary";
import { fromApiVariant } from "../../editor/contract";
import { resolveAnswer } from "../../editor/answer-space";
import { singleSpace } from "../../editor/answer-parts";
import { exportFileName, groupLabel, newId, totalPoints } from "../../editor/sheet-logic";
import { effectiveLayout, hasKind, resolveDocType } from "../../settings/header-logic";
import { defaultPrintPrefs } from "../../settings/print-logic";
import type { Handlers } from "./index";

const worksheets = new Map<number, Worksheet>();
let prefs: PrintPrefs = defaultPrintPrefs();
let nextId = 1;

const now = () => new Date().toISOString();
const notFound = (): never => {
  throw { code: "not_found" };
};
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const offline = () => typeof navigator !== "undefined" && navigator.onLine === false;

function summary(w: Worksheet): WorksheetSummary {
  return {
    id: w.id!,
    title: w.title,
    doc_type: w.doc_type,
    item_count: w.doc.groups[0]?.items.length ?? 0,
    total_points: totalPoints(w.doc.groups[0]?.items ?? []),
    has_group_b: w.doc.groups.length > 1,
    group_count: w.doc.groups.length,
    is_draft: w.is_draft,
    updated_at: w.updated_at ?? now(),
  };
}

// ---------------------------------------------------------------------------------------------------------------
// Tiny file builders

/** Plain text lines of a document (math shown as a neutral marker — the mock has no math typesetter). */
function docText(doc: JsonValue | null): string {
  const out: string[] = [];
  const walk = (n: { type?: string; text?: string; content?: unknown[] }) => {
    if (n.type === "text" && n.text) out.push(n.text);
    else if (n.type === "mathInline" || n.type === "mathDisplay") out.push("[kepl.]");
    for (const c of (n.content ?? []) as (typeof n)[]) walk(c);
  };
  if (doc && typeof doc === "object") walk(doc as never);
  return out.join(" ").replace(/\s+/g, " ").trim();
}

/** Latin-1 safe text for the built-in PDF font (ő/ű have no WinAnsi code — the real exporter embeds full fonts). */
function latin1(s: string): string {
  return s
    .replace(/[őŐ]/g, (c) => (c === "ő" ? "ö" : "Ö"))
    .replace(/[űŰ]/g, (c) => (c === "ű" ? "ü" : "Ü"))
    .replace(/[–—]/g, "-")
    .replace(/[•]/g, "-")
    .replace(/[^ -ÿ\n]/g, "?");
}

function pdfEscape(s: string): string {
  return latin1(s).replace(/[\\()]/g, (c) => "\\" + c);
}

function wrap(s: string, width: number): string[] {
  const words = s.split(" ");
  const lines: string[] = [];
  let line = "";
  for (const w of words) {
    if ((line + " " + w).trim().length > width) {
      if (line) lines.push(line);
      line = w;
    } else line = (line + " " + w).trim();
  }
  if (line) lines.push(line);
  return lines;
}

function toBase64Latin1(s: string): string {
  return btoa(s);
}

function toBase64Bytes(bytes: Uint8Array): string {
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}

function sheetLines(req: ExportRequest): { title: string; lines: string[] } {
  const w = req.worksheet;
  const v = fromApiVariant(req.variant);
  const label = groupLabel(v.group, w.doc.groups.length);
  const items = w.doc.groups[v.group]?.items ?? [];
  const solutions = v.solutions;
  const title = (w.title || "Névtelen dolgozat") + (solutions ? " - Modellmegoldás" : "") + (label ? ` (${label} változat)` : "");
  const lines: string[] = [];
  if (!solutions && hasKind(effectiveLayout(w.doc.header_layout, prefs, w.doc_type), "name"))
    lines.push(`Név: ____________________   Osztály: ______   Dátum: ____________${label ? `   Csoport: ${label}` : ""}`, "");
  items.forEach((it, i) => {
    lines.push(`${i + 1}. feladat${it.points != null ? ` (${it.points} pont)` : ""}`);
    lines.push(...wrap(docText(it.content_doc), 86));
    if (solutions) lines.push(...wrap("Megoldás: " + (docText(it.solution_doc) || "-"), 86));
    lines.push("");
  });
  lines.push("", "Bemutató mód: ez egy egyszerűsített előnézet, a program a valódi nyomdai lapot készíti el.");
  return { title, lines };
}

/** Page images for the demo mode: a simplified sheet drawn on a canvas (text, dotted lines, grids). */
function renderPageImages(req: ExportRequest, dpi: number): string[] {
  const w = req.worksheet;
  const v = fromApiVariant(req.variant);
  const items = w.doc.groups[v.group]?.items ?? [];
  const k = dpi / 96;
  const W = 794;
  const H = 1123;
  const pages: string[] = [];
  let canvas: HTMLCanvasElement | null = null;
  let ctx: CanvasRenderingContext2D | null = null;
  let y = 0;

  const newPage = () => {
    if (canvas) pages.push(canvas.toDataURL("image/png"));
    canvas = document.createElement("canvas");
    canvas.width = Math.round(W * k);
    canvas.height = Math.round(H * k);
    ctx = canvas.getContext("2d");
    if (!ctx) throw { code: "export_failed" };
    ctx.scale(k, k);
    ctx.fillStyle = "#fff";
    ctx.fillRect(0, 0, W, H);
    ctx.fillStyle = "#111";
    y = 76;
  };
  const text = (t: string, x: number, size = 15, bold = false) => {
    if (!ctx) return;
    ctx.font = `${bold ? "bold " : ""}${size}px serif`;
    ctx.fillStyle = "#111";
    ctx.fillText(t, x, y);
  };
  const ensure = (h: number) => {
    if (!canvas || y + h > H - 70) newPage();
  };
  const mm = (n: number) => (n * 96) / 25.4;

  newPage();
  const { title } = sheetLines(req);
  text(title, 76, 20, true);
  y += 34;
  if (!v.solutions && hasKind(effectiveLayout(w.doc.header_layout, prefs, w.doc_type), "name")) {
    text("Név: ____________________   Osztály: ______   Dátum: ____________", 76, 15);
    y += 30;
  }
  items.forEach((it, i) => {
    ensure(80);
    text(`${i + 1}. feladat${it.points != null ? ` (${it.points} pont)` : ""}`, 76, 16, true);
    y += 22;
    for (const l of wrap(docText(it.content_doc), 80)) {
      ensure(24);
      text(l, 76, 15);
      y += 21;
    }
    if (v.solutions) {
      for (const l of wrap("Megoldás: " + (docText(it.solution_doc) || "-"), 80)) {
        ensure(24);
        text(l, 76, 15);
        y += 21;
      }
    } else if (ctx) {
      const a = resolveAnswer(singleSpace(it.answers), w.doc.default_answer, resolveDocType(prefs, w.doc_type).default_answer);
      const c = ctx;
      c.strokeStyle = "#777";
      c.lineWidth = 1;
      if (a.kind === "lines") {
        for (let n = 0; n < a.count; n++) {
          ensure(mm(8));
          y += mm(8);
          c.setLineDash([1, 3]);
          c.beginPath();
          c.moveTo(76, y);
          c.lineTo(W - 76, y);
          c.stroke();
        }
      } else if (a.kind === "grid" || a.kind === "blank") {
        const h = mm(a.height_mm);
        ensure(h);
        if (a.kind === "grid") {
          c.strokeStyle = "#bbb";
          c.setLineDash([]);
          for (let gx = 76; gx <= W - 76; gx += mm(5)) {
            c.beginPath();
            c.moveTo(gx, y);
            c.lineTo(gx, y + h);
            c.stroke();
          }
          for (let gy = y; gy <= y + h; gy += mm(5)) {
            c.beginPath();
            c.moveTo(76, gy);
            c.lineTo(W - 76, gy);
            c.stroke();
          }
        }
        y += h;
      } else if (a.kind === "coordinate") {
        const h = mm(80);
        ensure(h);
        c.setLineDash([]);
        c.strokeRect(76 + 120, y + 4, W - 152 - 240, h - 8);
        y += h;
      } else if (a.kind === "value_table") {
        ensure(60);
        c.setLineDash([]);
        c.strokeRect(76, y + 6, 300, 48);
        y += 60;
      } else if (a.kind === "short_answer") {
        ensure(30);
        y += 24;
        text("Válasz: ………………………………", 76, 15);
      } else if (a.kind === "choice") {
        ensure(40);
        c.setLineDash([]);
        c.strokeRect(W - 76 - 40, y + 4, 34, 34);
        y += 40;
      } else if (a.kind === "table" || a.kind === "true_false" || a.kind === "box_plot_template" || a.kind === "figure") {
        // Demo mode only sketches the space of the structured templates (ADR-027).
        const h = a.kind === "figure" ? mm(50) : a.kind === "table" ? 30 * a.cells.length : 60;
        ensure(h);
        c.setLineDash([]);
        c.strokeRect(76, y + 4, a.kind === "figure" ? mm(a.width_mm ?? 70) : 300, h - 8);
        y += h;
      }
      c.setLineDash([]);
    }
    y += 20;
  });
  if (canvas) pages.push((canvas as HTMLCanvasElement).toDataURL("image/png"));
  return pages;
}

/** A minimal one-page PDF (Helvetica, WinAnsi) with correct xref offsets. */
function buildPdf(title: string, lines: string[]): string {
  const ops: string[] = ["BT", "/F2 16 Tf", "56 790 Td", `(${pdfEscape(title)}) Tj`, "/F1 11 Tf", "0 -28 Td"];
  for (const l of lines.slice(0, 52)) ops.push(`(${pdfEscape(l)}) Tj`, "0 -14 Td");
  ops.push("ET");
  const stream = ops.join("\n");
  const objs = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    `<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`,
  ];
  let out = "%PDF-1.4\n%âãÏÓ\n";
  const offsets: number[] = [];
  objs.forEach((o, i) => {
    offsets.push(out.length);
    out += `${i + 1} 0 obj\n${o}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n`;
  for (const off of offsets) out += `${String(off).padStart(10, "0")} 00000 n \n`;
  out += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return out;
}

// Stored (uncompressed) zip — enough for a real, openable .docx.
const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(b: Uint8Array): number {
  let c = 0xffffffff;
  for (const x of b) c = CRC_TABLE[(c ^ x) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function buildZip(files: [string, string][]): Uint8Array {
  const enc = new TextEncoder();
  const chunks: Uint8Array[] = [];
  const central: Uint8Array[] = [];
  let offset = 0;
  for (const [name, text] of files) {
    const nameB = enc.encode(name);
    const data = enc.encode(text);
    const crc = crc32(data);
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(4, 20, true);
    local.setUint16(6, 0x0800, true); // UTF-8 names
    local.setUint32(14, crc, true);
    local.setUint32(18, data.length, true);
    local.setUint32(22, data.length, true);
    local.setUint16(26, nameB.length, true);
    chunks.push(new Uint8Array(local.buffer), nameB, data);
    const cen = new DataView(new ArrayBuffer(46));
    cen.setUint32(0, 0x02014b50, true);
    cen.setUint16(4, 20, true);
    cen.setUint16(6, 20, true);
    cen.setUint16(8, 0x0800, true);
    cen.setUint32(16, crc, true);
    cen.setUint32(20, data.length, true);
    cen.setUint32(24, data.length, true);
    cen.setUint16(28, nameB.length, true);
    cen.setUint32(42, offset, true);
    central.push(new Uint8Array(cen.buffer), nameB);
    offset += 30 + nameB.length + data.length;
  }
  const cenSize = central.reduce((s, c) => s + c.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, cenSize, true);
  end.setUint32(16, offset, true);
  const all = [...chunks, ...central, new Uint8Array(end.buffer)];
  const out = new Uint8Array(all.reduce((s, c) => s + c.length, 0));
  let p = 0;
  for (const c of all) {
    out.set(c, p);
    p += c.length;
  }
  return out;
}

const xmlEscape = (s: string) => s.replace(/[<>&"]/g, (c) => ({ "<": "&lt;", ">": "&gt;", "&": "&amp;", '"': "&quot;" })[c]!);

function buildDocx(title: string, lines: string[]): Uint8Array {
  const para = (t: string, bold = false) =>
    `<w:p><w:r>${bold ? "<w:rPr><w:b/></w:rPr>" : ""}<w:t xml:space="preserve">${xmlEscape(t)}</w:t></w:r></w:p>`;
  const body = [para(title, true), ...lines.map((l) => para(l))].join("");
  return buildZip([
    [
      "[Content_Types].xml",
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>`,
    ],
    [
      "_rels/.rels",
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>`,
    ],
    [
      "word/document.xml",
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>${body}</w:body></w:document>`,
    ],
  ]);
}

function exportResult(req: ExportRequest, ext: "pdf" | "docx", base64: string, start: number): ExportResult {
  const w = req.worksheet;
  return {
    saved_path: req.save_path,
    bytes_base64: req.save_path ? null : base64,
    file_name: exportFileName(w.title, w.doc_type, fromApiVariant(req.variant), ext, w.doc.groups.length),
    page_count: ext === "pdf" ? 1 : null,
    elapsed_ms: Math.round(performance.now() - start),
  };
}

// ---------------------------------------------------------------------------------------------------------------
// Fake AI

/** Bumps every integer in a formula a little (2 → 3, 12 → 14 …) — a stand-in for the real mutation pipeline. */
function tweakLatex(latex: string, seed: number): string {
  return latex.replace(/(?<![a-zA-Z\\_^\d]|\{,\}|[_^]\{)\d+(?!\{,\}|\d)/g, (m) => {
    const n = Number(m);
    if (n === 0 || n === 1) return m;
    return String(n + 1 + ((n + seed) % 2));
  });
}

export function tweakDoc(doc: JsonValue, seed: number): JsonValue {
  const walk = (n: Record<string, unknown>): Record<string, unknown> => {
    const out: Record<string, unknown> = { ...n };
    const attrs = n["attrs"] as Record<string, unknown> | undefined;
    if ((n["type"] === "mathInline" || n["type"] === "mathDisplay") && attrs && typeof attrs["latex"] === "string")
      out["attrs"] = { ...attrs, latex: tweakLatex(attrs["latex"], seed) };
    if (Array.isArray(n["content"])) out["content"] = (n["content"] as Record<string, unknown>[]).map(walk);
    return out;
  };
  return doc && typeof doc === "object" ? (walk(doc as Record<string, unknown>) as JsonValue) : doc;
}

function mutate(a: SheetItem, i: number, flag: boolean): SheetItem {
  return {
    ...structuredClone(a),
    id: newId(),
    origin_problem_id: null,
    content_doc: tweakDoc(a.content_doc, i),
    solution_doc: null,
    pair_id: a.id,
    verification: flag
      ? {
          status: "manual_check",
          reasons_hu: [
            "A gép nem tudta igazolni, hogy az új számokkal is egész megoldás jön ki.",
            "Három próbálkozás után ez a legjobb változat — kérlek, nézd át a számokat.",
          ],
          attempts: 3,
          family: "generic",
        }
      : { status: "verified", reasons_hu: [], attempts: 1, family: "quadratic_eq" },
  };
}

const p = (...content: JsonValue[]): JsonValue => ({ type: "paragraph", content });
const t = (text: string, bold = false): JsonValue => (bold ? { type: "text", text, marks: [{ type: "bold" }] } : { type: "text", text });
const m = (latex: string): JsonValue => ({ type: "mathInline", attrs: { latex } });
const md = (latex: string): JsonValue => ({ type: "mathDisplay", attrs: { latex } });

function modelSolution(): JsonValue {
  return {
    type: "doc",
    content: [
      p(t("1. Értelmezési tartomány meghatározása", true)),
      p(t("Az egyenlet minden valós "), m("x"), t(" esetén értelmezett, kikötésre nincs szükség.")),
      p(t("2. Alkalmazott tételek, összefüggések", true)),
      p(t("A másodfokú egyenlet megoldóképlete:")),
      md("x_{1,2}=\\frac{-b\\pm\\sqrt{b^2-4ac}}{2a}"),
      p(t("3. Részletes számítási lépések", true)),
      p(t("Itt "), m("a=3"), t(", "), m("b=-5"), t(", "), m("c=2"), t(", így a diszkrimináns "), m("D=25-24=1"), t(".")),
      md("x_{1,2}=\\frac{5\\pm 1}{6}"),
      p(t("Tehát "), m("x_1=1"), t(" és "), m("x_2=\\frac{2}{3}"), t(".")),
      p(t("4. Ellenőrzés és szöveges válasz", true)),
      p(t("Visszahelyettesítve mindkét gyök kielégíti az egyenletet. "), t("Válasz: az egyenlet megoldásai 1 és 2/3.", true)),
    ],
  };
}

/** Megoldókulcs (level `brief`). */
function briefSolution(): JsonValue {
  return { type: "doc", content: [p(t("a) ", true), m("x_1=1"), t(", "), m("x_2=\\frac{2}{3}"), t(" (2 pont)"))] };
}

/** Javítási útmutató (level `grading`): one table per part, step | points | italic note. */
function gradingSolution(): JsonValue {
  const it = (s: string) => ({ type: "text", text: s, marks: [{ type: "italic" }] });
  const cell = (...c: JsonValue[]) => ({ type: "tableCell", content: c.length ? c : [{ type: "paragraph" }] });
  const row = (step: JsonValue, pts: string, note?: string) => ({
    type: "tableRow",
    content: [cell(step), cell(...(pts ? [p(t(pts))] : [])), cell(...(note ? [p(it(note))] : []))],
  });
  return {
    type: "doc",
    content: [
      { type: "table", content: [
        row(p(t("A megoldóképletbe helyettesítve: "), m("x_{1;2}=\\frac{5\\pm 1}{6}")), "1 pont", "Ez a pont jár, ha a diszkriminánst helyesen számolja."),
        row(p(m("x_1=1"), t(", "), m("x_2=\\frac{2}{3}")), "1-1 pont"),
      ] },
      p(t("Megjegyzés: ", true), t("Ha a vizsgázó csak az egyik gyököt adja meg, 1 pontot kaphat.")),
      p(t("Összesen: 3 pont", true)),
    ],
  };
}

// ---------------------------------------------------------------------------------------------------------------

export const sheetHandlers: Handlers = {
  list_worksheets: (): WorksheetSummary[] =>
    [...worksheets.values()].map(summary).sort((a, b) => b.updated_at.localeCompare(a.updated_at)),
  get_worksheet: (args) => worksheets.get(args["id"] as number) ?? notFound(),
  latest_draft: (): Worksheet | null => {
    const drafts = [...worksheets.values()].filter((w) => w.is_draft);
    drafts.sort((a, b) => (b.updated_at ?? "").localeCompare(a.updated_at ?? ""));
    return drafts[0] ?? null;
  },
  save_worksheet: (args): Worksheet => {
    const w = structuredClone(args["worksheet"] as Worksheet);
    const existing = [...worksheets.values()].find((x) => x.uuid === w.uuid);
    w.id = w.id ?? existing?.id ?? nextId++;
    w.updated_at = now();
    worksheets.set(w.id, w);
    return w;
  },
  delete_worksheet: (args) => {
    if (!worksheets.delete(args["id"] as number)) notFound();
    return null;
  },
  duplicate_worksheet: (args): Worksheet => {
    const src = worksheets.get(args["id"] as number) ?? notFound();
    const w: Worksheet = { ...structuredClone(src), id: nextId++, uuid: newId(), title: `${src.title || "Névtelen dolgozat"} (másolat)`, is_draft: true, updated_at: now() };
    worksheets.set(w.id!, w);
    return w;
  },

  export_pdf: (args): ExportResult => {
    const start = performance.now();
    const req = args["request"] as ExportRequest;
    const { title, lines } = sheetLines(req);
    return exportResult(req, "pdf", toBase64Latin1(buildPdf(title, lines)), start);
  },
  export_docx: (args): ExportResult => {
    const start = performance.now();
    const req = args["request"] as ExportRequest;
    const { title, lines } = sheetLines(req);
    return exportResult(req, "docx", toBase64Bytes(buildDocx(title, lines)), start);
  },

  render_pages: async (args): Promise<PagePreview> => {
    const start = performance.now();
    const req = args["request"] as ExportRequest;
    const dpi = typeof args["dpi"] === "number" ? (args["dpi"] as number) : 150;
    await sleep(250);
    const w = req.worksheet;
    return {
      pages: renderPageImages(req, dpi),
      dpi,
      file_name: exportFileName(w.title, w.doc_type, fromApiVariant(req.variant), "pdf", w.doc.groups.length),
      elapsed_ms: Math.round(performance.now() - start),
    };
  },
  generate_group: (args) => sheetHandlers["generate_group_b"]!(args),
  get_print_prefs: (): PrintPrefs => prefs,
  save_print_prefs: (args): PrintPrefs => {
    prefs = structuredClone(args["prefs"] as PrintPrefs);
    return prefs;
  },

  generate_group_b: async (args): Promise<GroupBResult> => {
    if (offline()) throw { code: "ai_offline" };
    const items = args["items"] as SheetItem[];
    await sleep(500 + 250 * items.length);
    if (items.length === 0) throw { code: "invalid_args" };
    // Flag the second task of a full sheet (a single-item regeneration always verifies).
    const out = items.map((a, i) => mutate(a, i, items.length > 1 && i === 1));
    const scoreA = items.reduce((s, x) => s + x.meta.nehezseg, 0);
    return { items: out, parity: { balanced: true, score_a: scoreA, score_b: scoreA, outliers: [] } };
  },
  generate_model_solution: async (args): Promise<ModelSolutionResult> => {
    if (offline()) throw { code: "ai_offline" };
    await sleep(700);
    const level = (args["level"] as SolutionLevel | undefined) ?? "detailed";
    const doc = level === "brief" ? briefSolution() : level === "grading" ? gradingSolution() : modelSolution();
    return { solution_doc: doc, notes_hu: [] };
  },
};
