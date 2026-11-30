/**
 * Mock handlers for worksheets, export and the AI pipelines ("Bemutató mód"). Owner: the editor workstream.
 * In-memory only; export returns tiny but valid PDF / .docx files so the preview and download flows are real.
 */
import type { ExportRequest } from "../../bindings/ExportRequest";
import type { ExportResult } from "../../bindings/ExportResult";
import type { GroupBResult } from "../../bindings/GroupBResult";
import type { ModelSolutionResult } from "../../bindings/ModelSolutionResult";
import type { PagePreview } from "../../bindings/PagePreview";
import type { PrintPrefs } from "../../bindings/PrintPrefs";
import type { JsonValue } from "../../bindings/serde_json/JsonValue";
import type { SheetItem } from "../../bindings/SheetItem";
import type { Worksheet } from "../../bindings/Worksheet";
import type { WorksheetSummary } from "../../bindings/WorksheetSummary";
import { newId, totalPoints } from "../../editor/sheet-logic";
import type { Handlers } from "./index";

const worksheets = new Map<number, Worksheet>();
let nextId = 1;

const now = () => new Date().toISOString();
const notFound = (): never => {
  throw { code: "not_found" };
};
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const offline = () => typeof navigator !== "undefined" && navigator.onLine === false;

/** Version label A, B, … — only when the sheet has ≥ 2 versions (mirrors `group_label` in Rust). */
function groupLabel(index: number, count: number): string | null {
  return count <= 1 ? null : String.fromCharCode(65 + (index % 26));
}

function summary(w: Worksheet): WorksheetSummary {
  const first = w.doc.groups[0]?.items ?? [];
  return {
    id: w.id!,
    title: w.title,
    doc_type: w.doc_type,
    item_count: first.length,
    total_points: totalPoints(first),
    has_group_b: w.doc.groups.length >= 2,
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
  const group = groupLabel(req.variant.group, w.doc.groups.length);
  const items = w.doc.groups[req.variant.group]?.items ?? [];
  const solutions = req.variant.solutions;
  const title =
    (w.title || "Névtelen dolgozat") + (solutions ? ` - Modellmegoldás${group ? ` (${group})` : ""}` : "");
  const lines: string[] = [];
  if (!solutions && w.doc_type === "temazaro")
    lines.push(
      `Név: ____________________   Osztály: ______   Dátum: ____________${group ? `   Csoport: ${group}` : ""}`,
      "",
    );
  items.forEach((it, i) => {
    lines.push(`${i + 1}. feladat${it.points != null ? ` (${it.points} pont)` : ""}`);
    lines.push(...wrap(docText(it.content_doc), 86));
    if (solutions) lines.push(...wrap("Megoldás: " + (docText(it.solution_doc) || "-"), 86));
    lines.push("");
  });
  lines.push("", "Bemutató mód: ez egy egyszerűsített előnézet, a program a valódi nyomdai lapot készíti el.");
  return { title, lines };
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

/** Suggested file name (simplified mirror of `hm_export::suggested_file_name`). */
function mockFileName(req: ExportRequest, ext: "pdf" | "docx"): string {
  const w = req.worksheet;
  const base =
    w.title
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^A-Za-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "")
      .slice(0, 60) || "feladatlap";
  const parts = [base, w.doc_type === "temazaro" ? "TZ" : "GY"];
  const label = groupLabel(req.variant.group, w.doc.groups.length);
  if (label) parts.push(label);
  if (req.variant.solutions) parts.push("megoldas");
  return `${parts.join("_")}.${ext}`;
}

/** One A4 "page" as an SVG data URL (the mock has no typesetter; the real backend returns PNG pages). */
function mockPage(title: string, lines: string[]): string {
  const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
  const text = lines
    .slice(0, 48)
    .map((l, i) => `<text x="56" y="${110 + i * 14}" font-size="10">${esc(l)}</text>`)
    .join("");
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="595" height="842" viewBox="0 0 595 842">` +
    `<rect width="595" height="842" fill="#fff"/><text x="56" y="80" font-size="15" font-weight="bold">${esc(title)}</text>` +
    `${text}</svg>`;
  return `data:image/svg+xml;base64,${toBase64Bytes(new TextEncoder().encode(svg))}`;
}

const DEFAULT_PRINT_PREFS: PrintPrefs = {
  temazaro: {
    header_fields: ["name", "class", "date", "group", "score", "grade"],
    default_answer: { kind: "lines", count: 6 },
    two_columns: false,
  },
  gyakorlo: { header_fields: ["date", "total_points"], default_answer: { kind: "none" }, two_columns: false },
  number_style: "feladat",
  points_placement: "right",
  show_source_on_student_sheet: false,
  font_size_pt: 11,
  school_name: "",
  teacher_name: "",
  time_minutes: 45,
  page_numbers: true,
};
let printPrefs: PrintPrefs = structuredClone(DEFAULT_PRINT_PREFS);

function exportResult(req: ExportRequest, ext: "pdf" | "docx", base64: string, start: number): ExportResult {
  return {
    saved_path: req.save_path,
    bytes_base64: req.save_path ? null : base64,
    file_name: mockFileName(req, ext),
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

  render_pages: (args): PagePreview => {
    const start = performance.now();
    const req = args["request"] as ExportRequest;
    const { title, lines } = sheetLines(req);
    const dpi = Math.min(300, Math.max(36, (args["dpi"] as number | undefined) ?? 150));
    return {
      pages: [mockPage(title, lines)],
      dpi,
      file_name: mockFileName(req, "pdf"),
      elapsed_ms: Math.round(performance.now() - start),
    };
  },
  get_print_prefs: (): PrintPrefs => printPrefs,
  save_print_prefs: (args): PrintPrefs => {
    const p = structuredClone(args["prefs"] as PrintPrefs);
    p.font_size_pt = Math.min(13, Math.max(10, p.font_size_pt));
    printPrefs = p;
    return printPrefs;
  },

  generate_group: (args) => sheetHandlers["generate_group_b"]!(args),
  generate_group_b: async (args): Promise<GroupBResult> => {
    if (offline()) throw { code: "ai_offline" };
    const items = args["items"] as SheetItem[];
    await sleep(500 + 250 * items.length);
    // Flag the second task of a full sheet (a single-item regeneration always verifies).
    const out = items.map((a, i) => mutate(a, i, items.length > 1 && i === 1));
    const scoreA = items.reduce((s, x) => s + x.meta.nehezseg, 0);
    return { items: out, parity: { balanced: true, score_a: scoreA, score_b: scoreA, outliers: [] } };
  },
  generate_model_solution: async (): Promise<ModelSolutionResult> => {
    if (offline()) throw { code: "ai_offline" };
    await sleep(700);
    return { solution_doc: modelSolution() };
  },
};
