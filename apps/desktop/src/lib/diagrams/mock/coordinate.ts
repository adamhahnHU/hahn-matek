/** Demo renderer — A. coordinate system with sampled function graphs. */
import type { CoordinateSpec } from "../../bindings/CoordinateSpec";
import type { FunctionFamily } from "../../bindings/FunctionFamily";
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import { evaluate, formulaSegs, inDomain } from "../formula";
import { formatHu } from "../num";
import {
  arrowHead,
  doc,
  dot,
  esc,
  fail,
  line,
  pt,
  r2,
  text,
  type Pt,
} from "./svg";

function niceStep(span: number): number {
  if (span <= 24) return 1;
  if (span <= 48) return 2;
  if (span <= 120) return 5;
  if (span <= 240) return 10;
  if (span <= 600) return 50;
  return 100;
}

function validFamily(f: FunctionFamily): boolean {
  if (f.type === "piecewise")
    return (
      f.pieces.length > 0 &&
      f.pieces.every(
        (p) => p.family.type !== "piecewise" && validFamily(p.family),
      )
    );
  if (f.type === "through_points")
    return (
      f.points.length >= 2 &&
      f.points.every((q, i) => i === 0 || q[0] > f.points[i - 1]![0])
    );
  const vals = Object.values(f).filter(
    (v): v is number => typeof v === "number",
  );
  if (!vals.every(Number.isFinite)) return false;
  if ((f.type === "exp" || f.type === "log") && (f.base <= 0 || f.base === 1))
    return false;
  return true;
}

/** Roots / pairwise crossings of `g` on [x0, x1] by sign change + bisection. */
function crossings(g: (x: number) => number, x0: number, x1: number): number[] {
  const out: number[] = [];
  const n = 600;
  let px = x0;
  let py = g(px);
  for (let i = 1; i <= n; i++) {
    const x = x0 + ((x1 - x0) * i) / n;
    const y = g(x);
    if (Number.isFinite(py) && Number.isFinite(y)) {
      if (py === 0) out.push(px);
      else if (py * y < 0) {
        let a = px;
        let b = x;
        for (let k = 0; k < 50; k++) {
          const m = (a + b) / 2;
          if (g(a) * g(m) <= 0) b = m;
          else a = m;
        }
        const r = (a + b) / 2;
        if (Math.abs(g(r)) < 1e-6) out.push(r);
      }
    }
    px = x;
    py = y;
  }
  if (py === 0) out.push(px);
  return out.filter(
    (v, i, arr) => i === 0 || Math.abs(v - (arr[i - 1] ?? 0)) > 1e-6,
  );
}

export function renderCoordinate(s: CoordinateSpec): RenderedDiagram {
  const xr = s.x_max - s.x_min;
  const yr = s.y_max - s.y_min;
  // Same limit as the real renderer (`coordinate.rs` MAX_SPAN).
  if (!(xr > 0 && yr > 0) || xr > 2000 || yr > 2000) fail("invalid_range");
  if (s.functions.length > 3) fail("invalid_count");
  if (!s.functions.every((f) => validFamily(f.family)))
    fail("invalid_dimension");

  const u = Math.max(6, Math.min(560 / xr, 440 / yr, 46));
  const X = (x: number) => (x - s.x_min) * u;
  const Y = (y: number) => (s.y_max - y) * u;
  const W = xr * u;
  const H = yr * u;
  const out: string[] = [];
  const step = niceStep(Math.max(xr, yr));

  // grid
  if (s.grid) {
    for (let x = Math.ceil(s.x_min); x <= s.x_max + 1e-9; x++)
      out.push(line(pt(X(x), 0), pt(X(x), H), { w: 0.4 }));
    for (let y = Math.ceil(s.y_min); y <= s.y_max + 1e-9; y++)
      out.push(line(pt(0, Y(y)), pt(W, Y(y)), { w: 0.4 }));
  }

  // axes (at 0 when visible, else at the edge)
  const ax = s.y_min <= 0 && s.y_max >= 0 ? Y(0) : s.y_min > 0 ? H : 0;
  const ay = s.x_min <= 0 && s.x_max >= 0 ? X(0) : s.x_min > 0 ? 0 : W;
  out.push(
    line(pt(-8, ax), pt(W + 14, ax), { w: 1.4 }),
    arrowHead(pt(W + 16, ax), pt(1, 0)),
  );
  out.push(
    line(pt(ay, H + 8), pt(ay, -14), { w: 1.4 }),
    arrowHead(pt(ay, -16), pt(0, -1)),
  );
  out.push(text(pt(W + 14, ax + 16), "x"), text(pt(ay - 14, -12), "y"));

  if (s.tick_labels) {
    const first = Math.ceil(s.x_min / step) * step;
    for (let x = first; x <= s.x_max + 1e-9; x += step) {
      if (Math.abs(x) < 1e-9) continue;
      out.push(line(pt(X(x), ax - 4), pt(X(x), ax + 4), { w: 1.2 }));
      out.push(
        text(pt(X(x), ax + 15), formatHu(x), { size: 13, italic: false }),
      );
    }
    const firstY = Math.ceil(s.y_min / step) * step;
    for (let y = firstY; y <= s.y_max + 1e-9; y += step) {
      if (Math.abs(y) < 1e-9) continue;
      out.push(line(pt(ay - 4, Y(y)), pt(ay + 4, Y(y)), { w: 1.2 }));
      out.push(
        text(pt(ay - 8, Y(y)), formatHu(y), {
          size: 13,
          anchor: "end",
          italic: false,
        }),
      );
    }
    if (ax === Y(0) && ay === X(0))
      out.push(text(pt(ay - 9, ax + 13), "0", { size: 13, italic: false }));
  }

  // functions (clipped to the plot area)
  const curves: string[] = [];
  const labels: string[] = [];
  s.functions.forEach((f, idx) => {
    const g = (x: number) => evaluate(f.family, x);
    // Pieces of a piecewise function are separate strokes: no line across a jump.
    const fam = f.family;
    const piece = (x: number) => (fam.type === "piecewise" ? fam.pieces.findIndex((p) => inDomain(p.domain, x)) : 0);
    let prevPiece = -1;
    const n = 900;
    let d = "";
    let pen = false;
    let prev: number | null = null;
    const visible: Pt[] = [];
    for (let i = 0; i <= n; i++) {
      const x = s.x_min + (xr * i) / n;
      const y = g(x);
      const ok = Number.isFinite(y) && y > s.y_min - yr && y < s.y_max + yr;
      const pc = piece(x);
      const jump = (prev !== null && Math.abs(y - prev) > yr * 0.8) || pc !== prevPiece;
      prevPiece = pc;
      if (!ok || jump) pen = false;
      if (ok) {
        d += `${pen ? "L" : "M"}${r2(X(x))} ${r2(Y(y))}`;
        pen = true;
        if (y >= s.y_min + yr * 0.06 && y <= s.y_max - yr * 0.06)
          visible.push(pt(X(x), Y(y)));
      }
      prev = ok ? y : null;
    }
    curves.push(
      `<path d="${d}" fill="none" stroke="#000" stroke-width="2"${f.dashed ? ` stroke-dasharray="8 5"` : ""}/>`,
    );
    // Spread the labels along the curves so two formulas never sit on top of each other.
    const at = visible[Math.floor((visible.length - 1) * (0.92 - 0.3 * idx))];
    if (f.show_label && at) {
      const segs = formulaSegs(f.name, f.family)
        .map((sg) =>
          sg.kind === "normal"
            ? `<tspan>${esc(sg.text)}</tspan>`
            : `<tspan baseline-shift="${sg.kind === "sup" ? "super" : "sub"}" font-size="11">${esc(sg.text)}</tspan>`,
        )
        .join("");
      const lx = Math.max(140, Math.min(at.x - 8, W - 4));
      const ly = Math.max(14, Math.min(H - 8, at.y + (idx % 2 ? 22 : -14)));
      labels.push(
        `<text x="${r2(lx)}" y="${r2(ly)}" font-size="16" text-anchor="end" font-style="italic" fill="#000" stroke="#fff" stroke-width="4" paint-order="stroke">${segs}</text>`,
      );
    }
  });
  out.push(
    `<clipPath id="hm-plot"><rect x="0" y="0" width="${r2(W)}" height="${r2(H)}"/></clipPath>`,
  );
  out.push(`<g clip-path="url(#hm-plot)">${curves.join("")}</g>`);

  // key points
  const marks: Pt[] = [];
  if (s.auto_key_points) {
    const gs = s.functions.map((f) => (x: number) => evaluate(f.family, x));
    gs.forEach((g, i) => {
      for (const x of crossings(g, s.x_min, s.x_max)) marks.push(pt(x, 0));
      const fam = s.functions[i]?.family;
      if (fam?.type === "quadratic" && fam.a !== 0) {
        const vx = -fam.b / (2 * fam.a);
        marks.push(pt(vx, g(vx)));
      }
      if (fam?.type === "abs") marks.push(pt(fam.h, fam.k));
      for (let j = i + 1; j < gs.length; j++) {
        const h = gs[j]!;
        for (const x of crossings((t) => g(t) - h(t), s.x_min, s.x_max))
          marks.push(pt(x, g(x)));
      }
    });
  }
  for (const m of marks)
    if (m.x >= s.x_min && m.x <= s.x_max && m.y >= s.y_min && m.y <= s.y_max)
      out.push(dot(pt(X(m.x), Y(m.y)), 3.4));

  for (const p of s.points) {
    if (p.x < s.x_min || p.x > s.x_max || p.y < s.y_min || p.y > s.y_max)
      continue;
    const at = pt(X(p.x), Y(p.y));
    out.push(dot(at, 3.6));
    const coords = p.show_coords ? `(${formatHu(p.x)}; ${formatHu(p.y)})` : "";
    const name = [p.label, coords].filter(Boolean).join("");
    if (name)
      out.push(
        text(pt(at.x + 7, at.y - 12), name, {
          size: 16,
          anchor: "start",
          italic: false,
        }),
      );
  }
  out.push(...labels);

  const names = s.functions
    .map((f) =>
      formulaSegs(f.name, f.family)
        .map((x) => x.text)
        .join(""),
    )
    .join(", ");
  return doc(
    { minX: -44, minY: -30, maxX: W + 30, maxY: H + 30 },
    out.join(""),
    `Koordináta-rendszer${names ? `: ${names}` : ""}`,
  );
}
