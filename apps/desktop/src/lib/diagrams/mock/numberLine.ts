/** Demo renderer — E. number line with intervals (filled/hollow endpoints, raised bars). */
import type { NumberLineSpec } from "../../bindings/NumberLineSpec";
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import { formatHu } from "../num";
import { arrowHead, doc, dot, fail, line, pt, text } from "./svg";

export function renderNumberLine(s: NumberLineSpec): RenderedDiagram {
  if (!(s.max > s.min) || !(s.step > 0) || (s.max - s.min) / s.step > 400) fail("invalid_range");
  if (s.intervals.length > 4 || (s.points?.length ?? 0) > 12) fail("invalid_count");
  for (const iv of s.intervals) if (iv.from && iv.to && iv.from.value > iv.to.value) fail("invalid_range");

  const W = 640;
  const X = (v: number) => ((v - s.min) / (s.max - s.min)) * W;
  const Y0 = 0;
  const out: string[] = [];
  const left = -14;
  const right = W + 22;
  out.push(line(pt(left, Y0), pt(right, Y0), { w: 1.5 }), arrowHead(pt(right + 2, Y0), pt(1, 0)));

  const every = Math.max(1, Math.round(s.label_every));
  const count = Math.round((s.max - s.min) / s.step);
  for (let i = 0; i <= count; i++) {
    const v = s.min + i * s.step;
    const big = i % every === 0;
    out.push(line(pt(X(v), Y0 - (big ? 6 : 4)), pt(X(v), Y0 + (big ? 6 : 4)), { w: 1.2 }));
    if (big) out.push(text(pt(X(v), Y0 + 20), formatHu(v), { size: 15, italic: false }));
  }

  let top = -20;
  const axisOnly = s.blank === "axis_only";
  const points = axisOnly ? [] : (s.points ?? []).filter((q) => q.value >= s.min && q.value <= s.max);
  const lift = points.some((q) => (q.label ?? "").trim()) ? 26 : 0;
  (axisOnly ? [] : s.intervals).forEach((iv, i) => {
    const y = Y0 - 24 - lift - 34 * i;
    const x1 = iv.from ? X(iv.from.value) : left;
    const x2 = iv.to ? X(iv.to.value) : right - 6;
    out.push(line(pt(x1, y), pt(x2, y), { w: 3.2 }));
    if (!iv.from) out.push(arrowHead(pt(left - 4, y), pt(-1, 0), 11));
    if (!iv.to) out.push(arrowHead(pt(right, y), pt(1, 0), 11));
    for (const e of [iv.from, iv.to]) {
      if (!e) continue;
      out.push(line(pt(X(e.value), y), pt(X(e.value), Y0), { w: 1, dashed: true }));
      out.push(dot(pt(X(e.value), y), 5.2, e.closed));
    }
    if (iv.label) out.push(text(pt((Math.max(x1, 0) + Math.min(x2, W)) / 2, y - 15), iv.label, { size: 17, italic: false }));
    top = y - 30;
  });

  for (const q of points) {
    const label = (q.label ?? "").trim();
    if (label) out.push(text(pt(X(q.value), Y0 - 14), label, { size: 17, italic: false }));
    out.push(dot(pt(X(q.value), Y0), 5.2, q.closed));
    top = Math.min(top, Y0 - 40);
  }

  const caption = (axisOnly ? [] : s.intervals).map((iv) => iv.label).filter(Boolean).join("; ");
  return doc({ minX: left - 20, minY: top, maxX: right + 16, maxY: Y0 + 36 }, out.join(""), `Számegyenes${caption ? `: ${caption}` : ""}`);
}
