/** Demo renderer — C. quadrilaterals and solids (cavalier projection, hidden edges dashed). */
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import type { ShapeSpec } from "../../bindings/ShapeSpec";
import { SHAPES, dimValue } from "../model";
import { add, doc, dot, fail, line, mid, mul, pt, r2, rightMark, sub, text, unit, type Pt } from "./svg";

interface Edge {
  p: Pt;
  q: Pt;
  dashed?: boolean;
  w?: number;
}
interface Label {
  at: Pt;
  text: string;
  /** Outward direction in math coordinates. */
  dir: Pt;
}

const NAMES = ["A", "B", "C", "D", "E", "F", "G", "H"];
const DEPTH = pt(Math.SQRT1_2 * 0.5, Math.SQRT1_2 * 0.5);

export function renderShape(s: ShapeSpec): RenderedDiagram {
  const info = SHAPES[s.shape];
  for (const d of info.dims) {
    const v = dimValue(s, d.key);
    if (!Number.isFinite(v) || v <= 0) fail("invalid_dimension");
    if (d.key === "angle_deg" && v >= 180) fail("invalid_dimension");
  }
  const L = (k: string) => s.labels[k] ?? "";
  const edges: Edge[] = [];
  const labels: Label[] = [];
  const vertices: Pt[] = [];
  const extra: ((T: (p: Pt) => Pt) => string)[] = [];
  const ellipses: { c: Pt; rx: number; ry: number; front: boolean; back: "solid" | "dashed" }[] = [];
  const centers: Pt[] = [];
  const quad = (A: Pt, B: Pt, C: Pt, D: Pt) => {
    vertices.push(A, B, C, D);
    edges.push({ p: A, q: B, w: 2 }, { p: B, q: C, w: 2 }, { p: C, q: D, w: 2 }, { p: D, q: A, w: 2 });
  };
  const heightFrom = (top: Pt, foot: Pt, along: Pt) => {
    if (!s.show_height) return;
    edges.push({ p: top, q: foot, dashed: true, w: 1.3 });
    extra.push((T) => rightMark(T(foot), sub(T(top), T(foot)), sub(T(along), T(foot)), 11));
    labels.push({ at: mid(top, foot), text: L("m"), dir: pt(-1, 0) });
  };

  switch (s.shape) {
    case "rectangle": {
      const [A, B, C, D] = [pt(0, 0), pt(s.a, 0), pt(s.a, s.b), pt(0, s.b)];
      quad(A, B, C, D);
      labels.push({ at: mid(A, B), text: L("a"), dir: pt(0, -1) }, { at: mid(B, C), text: L("b"), dir: pt(1, 0) });
      if (L("d")) {
        edges.push({ p: A, q: C, w: 1.2 });
        labels.push({ at: mid(A, C), text: L("d"), dir: unit(pt(-s.b, s.a)) });
      }
      break;
    }
    case "parallelogram":
    case "rhombus": {
      const side = s.shape === "rhombus" ? s.a : s.b;
      const t = (s.angle_deg * Math.PI) / 180;
      const A = pt(0, 0);
      const B = pt(s.a, 0);
      const D = pt(side * Math.cos(t), side * Math.sin(t));
      const C = add(B, D);
      quad(A, B, C, D);
      labels.push({ at: mid(A, B), text: L("a"), dir: pt(0, -1) });
      labels.push({ at: mid(A, D), text: s.shape === "rhombus" ? "" : L("b"), dir: unit(pt(-D.y, D.x)) });
      heightFrom(D, pt(D.x, 0), B);
      if (L("d")) {
        edges.push({ p: A, q: C, w: 1.2 });
        labels.push({ at: mid(A, C), text: L("d"), dir: pt(0, 1) });
      }
      break;
    }
    case "trapezoid": {
      const off = (s.a - s.c) / 2;
      const [A, B, C, D] = [pt(0, 0), pt(s.a, 0), pt(off + s.c, s.h), pt(off, s.h)];
      quad(A, B, C, D);
      labels.push({ at: mid(A, B), text: L("a"), dir: pt(0, -1) }, { at: mid(D, C), text: L("c"), dir: pt(0, 1) });
      labels.push({ at: mid(B, C), text: L("b"), dir: unit(pt(C.y - B.y, -(C.x - B.x))) });
      heightFrom(D, pt(D.x, 0), B);
      if (L("d")) {
        edges.push({ p: A, q: C, w: 1.2 });
        labels.push({ at: mid(A, C), text: L("d"), dir: pt(0, 1) });
      }
      break;
    }
    case "kite": {
      const e = s.a;
      const f = s.b;
      const [A, B, C, D] = [pt(0, 0), pt(e * 0.3, -f / 2), pt(e, 0), pt(e * 0.3, f / 2)];
      quad(A, B, C, D);
      edges.push({ p: A, q: C, dashed: true, w: 1.2 }, { p: B, q: D, dashed: true, w: 1.2 });
      labels.push({ at: mid(A, D), text: L("a"), dir: pt(-0.5, 1) }, { at: mid(D, C), text: L("b"), dir: pt(0.5, 1) });
      labels.push({ at: mid(A, C), text: L("d"), dir: pt(0.3, -1) });
      break;
    }
    case "cube":
    case "cuboid": {
      const w = s.a;
      const dpt = s.shape === "cube" ? s.a : s.b;
      const hgt = s.shape === "cube" ? s.a : s.c;
      const dep = mul(DEPTH, dpt);
      const up = pt(0, hgt);
      const A = pt(0, 0);
      const B = pt(w, 0);
      const C = add(B, dep);
      const D = add(A, dep);
      const [E, F, G, H] = [add(A, up), add(B, up), add(C, up), add(D, up)];
      vertices.push(A, B, C, D, E, F, G, H);
      for (const [p, q] of [[A, B], [B, C], [E, F], [F, G], [G, H], [H, E], [A, E], [B, F], [C, G]] as [Pt, Pt][]) edges.push({ p, q, w: 2 });
      for (const [p, q] of [[A, D], [D, C], [D, H]] as [Pt, Pt][]) edges.push({ p, q, dashed: true, w: 1.3 });
      labels.push({ at: mid(A, B), text: L("a"), dir: pt(0, -1) });
      labels.push({ at: mid(B, C), text: s.shape === "cube" ? "" : L("b"), dir: pt(1, -0.6) });
      labels.push({ at: mid(B, F), text: s.shape === "cube" ? "" : L("c"), dir: pt(1, 0) });
      if (L("d")) {
        edges.push({ p: A, q: G, dashed: true, w: 1.2 });
        labels.push({ at: mid(A, G), text: L("d"), dir: pt(-0.4, 1) });
      }
      break;
    }
    case "cylinder":
    case "cone": {
      const ry = s.r * 0.32;
      const base = pt(0, 0);
      const top = pt(0, s.h);
      ellipses.push({ c: base, rx: s.r, ry, front: true, back: "dashed" });
      centers.push(base);
      if (s.shape === "cylinder") {
        ellipses.push({ c: top, rx: s.r, ry, front: true, back: "solid" });
        edges.push({ p: pt(-s.r, 0), q: pt(-s.r, s.h), w: 2 }, { p: pt(s.r, 0), q: pt(s.r, s.h), w: 2 });
        centers.push(top);
      } else {
        edges.push({ p: pt(-s.r, 0), q: top, w: 2 }, { p: pt(s.r, 0), q: top, w: 2 });
        labels.push({ at: mid(pt(s.r, 0), top), text: L("s"), dir: pt(1, 0.4) });
      }
      if (s.show_height) {
        edges.push({ p: base, q: top, dashed: true, w: 1.3 });
        labels.push({ at: mid(base, top), text: L("m"), dir: pt(-1, 0) });
        extra.push((T) => rightMark(T(base), sub(T(top), T(base)), pt(1, 0), 10));
      }
      if (s.show_radius) {
        edges.push({ p: base, q: pt(s.r, 0), w: 1.3 });
        labels.push({ at: pt(s.r / 2, 0), text: L("r"), dir: pt(0, -1) });
      }
      break;
    }
    case "pyramid": {
      const dep = mul(DEPTH, s.a);
      const A = pt(0, 0);
      const B = pt(s.a, 0);
      const C = add(B, dep);
      const D = add(A, dep);
      const O = mid(A, C);
      const E = add(O, pt(0, s.h));
      vertices.push(A, B, C, D, E);
      for (const [p, q] of [[A, B], [B, C], [A, E], [B, E], [C, E]] as [Pt, Pt][]) edges.push({ p, q, w: 2 });
      for (const [p, q] of [[A, D], [D, C], [D, E]] as [Pt, Pt][]) edges.push({ p, q, dashed: true, w: 1.3 });
      labels.push({ at: mid(A, B), text: L("a"), dir: pt(0, -1) }, { at: mid(B, E), text: L("s"), dir: pt(1, 0.3) });
      if (s.show_height) {
        edges.push({ p: E, q: O, dashed: true, w: 1.3 });
        labels.push({ at: mid(E, O), text: L("m"), dir: pt(-1, 0) });
        centers.push(O);
      }
      break;
    }
    case "sphere": {
      const c = pt(0, 0);
      extra.push((T) => {
        const cc = T(c);
        const rr = T(pt(s.r, 0)).x - cc.x;
        return `<circle cx="${r2(cc.x)}" cy="${r2(cc.y)}" r="${r2(rr)}" fill="none" stroke="#000" stroke-width="2"/>`;
      });
      ellipses.push({ c, rx: s.r, ry: s.r * 0.3, front: true, back: "dashed" });
      centers.push(c);
      if (s.show_radius) {
        edges.push({ p: c, q: pt(s.r * Math.SQRT1_2, s.r * Math.SQRT1_2), w: 1.3 });
        labels.push({ at: pt((s.r * Math.SQRT1_2) / 2, (s.r * Math.SQRT1_2) / 2), text: L("r"), dir: pt(-0.7, 0.7) });
      }
      break;
    }
  }

  // Fit into the canvas (math y up → screen y down).
  const pts = [...edges.flatMap((e) => [e.p, e.q]), ...ellipses.flatMap((e) => [add(e.c, pt(-e.rx, -e.ry)), add(e.c, pt(e.rx, e.ry))])];
  if (s.shape === "sphere") pts.push(pt(-s.r, -s.r), pt(s.r, s.r));
  const minX = Math.min(...pts.map((p) => p.x));
  const maxX = Math.max(...pts.map((p) => p.x));
  const minY = Math.min(...pts.map((p) => p.y));
  const maxY = Math.max(...pts.map((p) => p.y));
  const k = Math.min(420 / (maxX - minX || 1), 300 / (maxY - minY || 1));
  const T = (p: Pt) => pt((p.x - minX) * k, (maxY - p.y) * k);

  const out: string[] = [];
  for (const el of ellipses) {
    const c = T(el.c);
    const rx = el.rx * k;
    const ry = el.ry * k;
    const l = `${r2(c.x - rx)} ${r2(c.y)}`;
    const r = `${r2(c.x + rx)} ${r2(c.y)}`;
    out.push(`<path d="M${l} A${r2(rx)} ${r2(ry)} 0 0 0 ${r}" fill="none" stroke="#000" stroke-width="2"/>`);
    out.push(
      `<path d="M${l} A${r2(rx)} ${r2(ry)} 0 0 1 ${r}" fill="none" stroke="#000" stroke-width="${el.back === "dashed" ? 1.3 : 2}"${el.back === "dashed" ? ` stroke-dasharray="6 4"` : ""}/>`,
    );
  }
  for (const e of edges) out.push(line(T(e.p), T(e.q), { w: e.w ?? 1.6, dashed: e.dashed ?? false }));
  for (const f of extra) out.push(f(T));
  for (const c of centers) out.push(dot(T(c), 2.4));
  for (const lb of labels) {
    if (!lb.text) continue;
    const d = unit(pt(lb.dir.x, -lb.dir.y));
    out.push(text(add(T(lb.at), mul(d, 15)), lb.text, { size: 17 }));
  }
  if (s.vertex_labels && vertices.length) {
    const cen = mul(vertices.reduce((acc, p) => add(acc, T(p)), pt(0, 0)), 1 / vertices.length);
    vertices.forEach((v, i) => {
      const sv = T(v);
      out.push(text(add(sv, mul(unit(sub(sv, cen)), 16)), NAMES[i] ?? "", { size: 17 }));
    });
  }

  const names: Record<string, string> = {
    parallelogram: "Paralelogramma",
    trapezoid: "Trapéz",
    rhombus: "Rombusz",
    kite: "Deltoid",
    rectangle: "Téglalap",
    cube: "Kocka",
    cuboid: "Téglatest",
    cylinder: "Henger",
    pyramid: "Négyzet alapú gúla",
    cone: "Kúp",
    sphere: "Gömb",
  };
  return doc({ minX: -36, minY: -36, maxX: (maxX - minX) * k + 36, maxY: (maxY - minY) * k + 36 }, out.join(""), names[s.shape] ?? "");
}
