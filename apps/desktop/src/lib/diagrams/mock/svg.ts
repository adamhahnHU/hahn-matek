/**
 * Tiny SVG helpers for the demo renderer (browser "Bemutató mód" only — the real renderer is `crates/diagrams`).
 * Output follows the same print rules: black on white, explicit strokes, escaped text, dashed hidden lines.
 */
import type { DiagramError } from "../../bindings/DiagramError";
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";

export type Pt = { x: number; y: number };

export const r2 = (v: number): string => String(Math.round(v * 100) / 100);
export const pt = (x: number, y: number): Pt => ({ x, y });
export const add = (a: Pt, b: Pt): Pt => pt(a.x + b.x, a.y + b.y);
export const sub = (a: Pt, b: Pt): Pt => pt(a.x - b.x, a.y - b.y);
export const mul = (a: Pt, k: number): Pt => pt(a.x * k, a.y * k);
export const len = (a: Pt): number => Math.hypot(a.x, a.y);
export const unit = (a: Pt): Pt => {
  const l = len(a) || 1;
  return pt(a.x / l, a.y / l);
};
export const mid = (a: Pt, b: Pt): Pt => pt((a.x + b.x) / 2, (a.y + b.y) / 2);

export function fail(code: DiagramError["code"]): never {
  throw { code: "diagram", reason: { code } };
}

export function esc(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

export const FONT = "Libertinus Serif, Cambria, Times New Roman, serif";

export function line(a: Pt, b: Pt, opts: { w?: number; dashed?: boolean } = {}): string {
  const dash = opts.dashed ? ` stroke-dasharray="6 4"` : "";
  return `<line x1="${r2(a.x)}" y1="${r2(a.y)}" x2="${r2(b.x)}" y2="${r2(b.y)}" stroke="#000" stroke-width="${opts.w ?? 1.6}"${dash} stroke-linecap="round"/>`;
}

export function path(d: string, opts: { w?: number; dashed?: boolean; fill?: string } = {}): string {
  const dash = opts.dashed ? ` stroke-dasharray="6 4"` : "";
  return `<path d="${d}" fill="${opts.fill ?? "none"}" stroke="#000" stroke-width="${opts.w ?? 1.6}"${dash} stroke-linejoin="round"/>`;
}

export function dot(p: Pt, r = 3.2, filled = true): string {
  return `<circle cx="${r2(p.x)}" cy="${r2(p.y)}" r="${r}" fill="${filled ? "#000" : "#fff"}" stroke="#000" stroke-width="1.6"/>`;
}

export function poly(points: Pt[], closed = true, opts: { w?: number; dashed?: boolean } = {}): string {
  const d = points.map((p, i) => `${i ? "L" : "M"}${r2(p.x)} ${r2(p.y)}`).join(" ") + (closed ? " Z" : "");
  return path(d, opts);
}

export function arrowHead(tip: Pt, dir: Pt, size = 9): string {
  const u = unit(dir);
  const n = pt(-u.y, u.x);
  const base = sub(tip, mul(u, size));
  const p1 = add(base, mul(n, size * 0.42));
  const p2 = sub(base, mul(n, size * 0.42));
  return `<path d="M${r2(tip.x)} ${r2(tip.y)} L${r2(p1.x)} ${r2(p1.y)} L${r2(p2.x)} ${r2(p2.y)} Z" fill="#000" stroke="#000" stroke-width="1"/>`;
}

/** Arc between two directions around `c` (the shorter way), e.g. an angle arc. */
export function angleArc(c: Pt, from: Pt, to: Pt, r: number): string {
  const t1 = Math.atan2(from.y - c.y, from.x - c.x);
  let d = Math.atan2(to.y - c.y, to.x - c.x) - t1;
  while (d <= -Math.PI) d += 2 * Math.PI;
  while (d > Math.PI) d -= 2 * Math.PI;
  const p1 = pt(c.x + r * Math.cos(t1), c.y + r * Math.sin(t1));
  const p2 = pt(c.x + r * Math.cos(t1 + d), c.y + r * Math.sin(t1 + d));
  return path(`M${r2(p1.x)} ${r2(p1.y)} A${r} ${r} 0 0 ${d > 0 ? 1 : 0} ${r2(p2.x)} ${r2(p2.y)}`, { w: 1.2 });
}

/** Hungarian right-angle mark: quarter arc with a central dot. */
export function rightMark(c: Pt, dirA: Pt, dirB: Pt, r = 15): string {
  const a = add(c, mul(unit(dirA), r));
  const b = add(c, mul(unit(dirB), r));
  const bis = unit(add(unit(dirA), unit(dirB)));
  return angleArc(c, a, b, r) + dot(add(c, mul(bis, r * 0.45)), 1.8);
}

/**
 * Text with the label markup: `_{…}` / `_x` subscript, `^{…}` / `^x` superscript (rest of the word).
 * Single-letter names are set in italics like in print.
 */
export function text(p: Pt, s: string, opts: { size?: number; anchor?: "start" | "middle" | "end"; italic?: boolean } = {}): string {
  if (!s) return "";
  const size = opts.size ?? 17;
  const italic = opts.italic ?? /^[A-Za-zα-ω](?:[_^].*)?$/.test(s);
  const parts: string[] = [];
  const re = /([_^])(\{([^}]*)\}|([^\s_^]+))/g;
  let last = 0;
  for (let m = re.exec(s); m; m = re.exec(s)) {
    if (m.index > last) parts.push(`<tspan>${esc(s.slice(last, m.index))}</tspan>`);
    const body = m[3] ?? m[4] ?? "";
    const shift = m[1] === "_" ? "sub" : "super";
    parts.push(`<tspan baseline-shift="${shift}" font-size="${Math.round(size * 0.68)}">${esc(body)}</tspan>`);
    last = m.index + m[0].length;
  }
  if (last < s.length) parts.push(`<tspan>${esc(s.slice(last))}</tspan>`);
  return `<text x="${r2(p.x)}" y="${r2(p.y)}" font-size="${size}" text-anchor="${opts.anchor ?? "middle"}" dominant-baseline="middle"${italic ? ` font-style="italic"` : ""} fill="#000">${parts.join("")}</text>`;
}

export interface Box {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export function doc(box: Box, body: string, alt: string, defs = ""): RenderedDiagram {
  const w = Math.ceil(box.maxX - box.minX);
  const h = Math.ceil(box.maxY - box.minY);
  const vb = `${Math.floor(box.minX)} ${Math.floor(box.minY)} ${w} ${h}`;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}" width="${w}" height="${h}" font-family="${FONT}" role="img" aria-label="${esc(alt)}">` +
    (defs ? `<defs>${defs}</defs>` : "") +
    `<rect x="${Math.floor(box.minX)}" y="${Math.floor(box.minY)}" width="${w}" height="${h}" fill="#fff" stroke="none"/>` +
    body +
    `</svg>`;
  return { svg, width: w, height: h, alt_hu: alt };
}
