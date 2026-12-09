/**
 * Demo renderer — D. Venn diagrams. Geometry is centred on the origin (like the Rust renderer), so the viewBox
 * has negative coordinates. Region outlines are built from circle arcs, so the click overlay matches exactly.
 */
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import type { VennRegion } from "../../bindings/VennRegion";
import type { VennLayout } from "../../bindings/VennLayout";
import type { VennSpec } from "../../bindings/VennSpec";
import { regionIds } from "../model";
import { doc, fail, r2, text, type Box } from "./svg";

interface Circle {
  x: number;
  y: number;
  r: number;
}

const LETTERS = ["a", "b", "c"];

function layout(n: number, kind: VennLayout = "standard"): { circles: Circle[]; frame: Box; labelAt: [number, number][] } {
  if (kind === "nested") {
    return n === 2
      ? {
          circles: [
            { x: 0, y: 0, r: 118 },
            { x: 36, y: 0, r: 60 },
          ],
          frame: { minX: -210, minY: -135, maxX: 210, maxY: 135 },
          labelAt: [
            [-120, -108],
            [36, -80],
          ],
        }
      : {
          circles: [
            { x: 0, y: 8, r: 150 },
            { x: 0, y: 44, r: 94 },
            { x: 0, y: 92, r: 40 },
          ],
          frame: { minX: -200, minY: -160, maxX: 200, maxY: 172 },
          labelAt: [
            [-120, -108],
            [0, -66],
            [0, 40],
          ],
        };
  }
  if (kind === "disjoint") {
    return n === 2
      ? {
          circles: [
            { x: -90, y: 0, r: 72 },
            { x: 90, y: 0, r: 72 },
          ],
          frame: { minX: -210, minY: -135, maxX: 210, maxY: 135 },
          labelAt: [
            [-90, -92],
            [90, -92],
          ],
        }
      : {
          circles: [
            { x: -100, y: -62, r: 70 },
            { x: 100, y: -62, r: 70 },
            { x: 0, y: 80, r: 70 },
          ],
          frame: { minX: -200, minY: -160, maxX: 200, maxY: 172 },
          labelAt: [
            [-100, -142],
            [100, -142],
            [0, 164],
          ],
        };
  }
  if (n === 2) {
    return {
      circles: [
        { x: -58, y: 0, r: 100 },
        { x: 58, y: 0, r: 100 },
      ],
      frame: { minX: -210, minY: -135, maxX: 210, maxY: 135 },
      labelAt: [
        [-140, -92],
        [140, -92],
      ],
    };
  }
  return {
    circles: [
      { x: -52, y: -34, r: 90 },
      { x: 52, y: -34, r: 90 },
      { x: 0, y: 54, r: 90 },
    ],
    frame: { minX: -200, minY: -160, maxX: 200, maxY: 172 },
    labelAt: [
      [-130, -118],
      [130, -118],
      [100, 136],
    ],
  };
}

const inside = (c: Circle, x: number, y: number) => (x - c.x) ** 2 + (y - c.y) ** 2 < c.r * c.r - 1e-6;

function regionOf(circles: Circle[], x: number, y: number): string {
  const id = circles.map((c, i) => (inside(c, x, y) ? LETTERS[i] : "")).join("");
  return id || "out";
}

interface Arc {
  c: Circle;
  t0: number;
  t1: number;
  inner: string;
  outer: string;
}

function arcs(circles: Circle[]): Arc[] {
  const out: Arc[] = [];
  circles.forEach((c, i) => {
    const ts: number[] = [];
    circles.forEach((o, j) => {
      if (i === j) return;
      const d = Math.hypot(o.x - c.x, o.y - c.y);
      if (d >= c.r + o.r || d <= Math.abs(c.r - o.r)) return;
      const base = Math.atan2(o.y - c.y, o.x - c.x);
      const half = Math.acos((c.r * c.r + d * d - o.r * o.r) / (2 * c.r * d));
      ts.push(base - half, base + half);
    });
    const sorted = ts.map((t) => (t + 2 * Math.PI) % (2 * Math.PI)).sort((p, q) => p - q);
    if (sorted.length === 0) sorted.push(0, Math.PI);
    sorted.forEach((t0, k) => {
      const t1 = k + 1 < sorted.length ? (sorted[k + 1] as number) : (sorted[0] as number) + 2 * Math.PI;
      const tm = (t0 + t1) / 2;
      const px = c.x + (c.r - 0.5) * Math.cos(tm);
      const py = c.y + (c.r - 0.5) * Math.sin(tm);
      const qx = c.x + (c.r + 0.5) * Math.cos(tm);
      const qy = c.y + (c.r + 0.5) * Math.sin(tm);
      out.push({ c, t0, t1, inner: regionOf(circles, px, py), outer: regionOf(circles, qx, qy) });
    });
  });
  return out;
}

/** Closed outline(s) of one region, chained from arcs (region kept on a consistent side). */
function outline(all: Arc[], id: string): string {
  type E = { sx: number; sy: number; ex: number; ey: number; d: string };
  const edges: E[] = [];
  for (const a of all) {
    if (a.inner !== id && a.outer !== id) continue;
    const fwd = a.inner === id;
    const [from, to] = fwd ? [a.t0, a.t1] : [a.t1, a.t0];
    const sx = a.c.x + a.c.r * Math.cos(from);
    const sy = a.c.y + a.c.r * Math.sin(from);
    const ex = a.c.x + a.c.r * Math.cos(to);
    const ey = a.c.y + a.c.r * Math.sin(to);
    const large = a.t1 - a.t0 > Math.PI ? 1 : 0;
    edges.push({ sx, sy, ex, ey, d: `A${a.c.r} ${a.c.r} 0 ${large} ${fwd ? 1 : 0} ${r2(ex)} ${r2(ey)}` });
  }
  let d = "";
  const used = new Set<number>();
  while (used.size < edges.length) {
    const startIdx = edges.findIndex((_, i) => !used.has(i));
    let cur = edges[startIdx]!;
    used.add(startIdx);
    d += `M${r2(cur.sx)} ${r2(cur.sy)} ${cur.d} `;
    for (let guard = 0; guard < edges.length; guard++) {
      const nextIdx = edges.findIndex((e, i) => !used.has(i) && Math.hypot(e.sx - cur.ex, e.sy - cur.ey) < 0.5);
      if (nextIdx < 0) break;
      cur = edges[nextIdx]!;
      used.add(nextIdx);
      d += `${cur.d} `;
    }
    d += "Z ";
  }
  return d.trim();
}

function check(s: VennSpec): void {
  if (s.set_count !== 2 && s.set_count !== 3) fail("invalid_count");
}

export function vennRegions(s: VennSpec): VennRegion[] {
  check(s);
  const { circles, frame } = layout(s.set_count, s.layout);
  const list = arcs(circles);
  return regionIds(s.set_count, s.universe, s.layout).map((id) => {
    if (id !== "out") return { id, path: outline(list, id) };
    const rect = `M${frame.minX} ${frame.minY} H${frame.maxX} V${frame.maxY} H${frame.minX} Z`;
    return { id, path: `${rect} ${outline(list, "out")}` };
  });
}

/** Label anchor: the grid sample inside the region that is farthest from every outline. */
function anchor(circles: Circle[], frame: Box, id: string): [number, number] {
  if (id === "out") return [frame.maxX - 34, frame.maxY - 22];
  let best: [number, number] = [0, 0];
  let bestD = -1;
  for (let x = frame.minX; x <= frame.maxX; x += 4) {
    for (let y = frame.minY; y <= frame.maxY; y += 4) {
      if (regionOf(circles, x, y) !== id) continue;
      const d = Math.min(...circles.map((c) => Math.abs(Math.hypot(x - c.x, y - c.y) - c.r)));
      if (d > bestD) {
        bestD = d;
        best = [x, y];
      }
    }
  }
  return best;
}

/** Region text shrinks (down to 10 px) when it is wider than the circle part it sits in. */
function fitSize(t: string, room: number): number {
  let size = 16;
  while (size > 10 && t.length * size * 0.55 > room) size -= 1;
  return size;
}

export function renderVenn(s: VennSpec): RenderedDiagram {
  check(s);
  const { circles, frame, labelAt } = layout(s.set_count, s.layout);
  const regions = vennRegions(s);
  const out: string[] = [];
  const defs = `<pattern id="hm-hatch" patternUnits="userSpaceOnUse" width="8" height="8" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="8" stroke="#000" stroke-width="1.2"/></pattern>`;
  for (const r of regions) {
    if (s.shaded.includes(r.id)) out.push(`<path d="${r.path}" fill="url(#hm-hatch)" fill-rule="evenodd" stroke="none"/>`);
  }
  if (s.universe) {
    out.push(
      `<rect x="${frame.minX}" y="${frame.minY}" width="${frame.maxX - frame.minX}" height="${frame.maxY - frame.minY}" fill="none" stroke="#000" stroke-width="1.8"/>`,
    );
    out.push(text({ x: frame.minX + 18, y: frame.minY + 20 }, s.universe_label, { size: 19 }));
  }
  circles.forEach((c, i) => {
    out.push(`<circle cx="${c.x}" cy="${c.y}" r="${c.r}" fill="none" stroke="#000" stroke-width="2"/>`);
    const [lx, ly] = labelAt[i] ?? [0, 0];
    const name = s.set_labels[i] ?? "";
    if (s.boxed_names && name) {
      const w = Math.max(24, name.length * 13 + 12);
      out.push(
        `<rect x="${lx - w / 2}" y="${ly - 17}" width="${w}" height="26" fill="#fff" stroke="#000" stroke-width="1.4"/>`,
      );
    }
    out.push(text({ x: lx, y: ly }, name, { size: 19 }));
  });
  for (const id of regionIds(s.set_count, s.universe, s.layout)) {
    const t = s.region_texts[id];
    if (!t) continue;
    const [x, y] = anchor(circles, frame, id);
    const room = id === "out" ? 160 : Math.min(...circles.map((c) => c.r)) * 1.6;
    out.push(
      `<g>${text({ x, y }, t, { size: fitSize(t, room), italic: false }).replace("<text ", `<text stroke="#fff" stroke-width="4" paint-order="stroke" `)}</g>`,
    );
  }
  const pad = 12;
  const box = s.universe
    ? { minX: frame.minX - pad, minY: frame.minY - pad, maxX: frame.maxX + pad, maxY: frame.maxY + pad }
    : { minX: frame.minX + 10, minY: frame.minY + 10, maxX: frame.maxX - 10, maxY: frame.maxY - 10 };
  const names = s.set_labels.slice(0, s.set_count).join(", ");
  return doc(box, out.join(""), `Halmazábra (${names})`, defs);
}
