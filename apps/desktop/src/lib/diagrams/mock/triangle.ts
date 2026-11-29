/** Demo renderer — B. triangles from side lengths, with arcs, special lines and circles. */
import type { RenderedDiagram } from "../../bindings/RenderedDiagram";
import type { TriangleSpec } from "../../bindings/TriangleSpec";
import type { Vertex } from "../../bindings/Vertex";
import { sidesFromInputs, triangleProblem } from "../model";
import { add, angleArc, doc, dot, fail, len, line, mid, mul, poly, pt, rightMark, sub, text, unit, type Pt } from "./svg";

const IDX: Record<Vertex, number> = { a: 0, b: 1, c: 2 };
const LOWER = ["a", "b", "c"];
const GREEK = ["α", "β", "γ"];

export function renderTriangle(s: TriangleSpec): RenderedDiagram {
  const [a, b, c] = sidesFromInputs(s.template, { a: s.sides[0], b: s.sides[1], c: s.sides[2] });
  if (triangleProblem([a, b, c])) fail("invalid_triangle");

  // Math coordinates: A at origin, B on the x axis, C above.
  const cx = (b * b + c * c - a * a) / (2 * c);
  const cy = Math.sqrt(Math.max(0, b * b - cx * cx));
  const minX = Math.min(0, cx);
  const maxX = Math.max(c, cx);
  const k = Math.min(440 / (maxX - minX), 300 / cy);
  const S = (x: number, y: number) => pt((x - minX) * k, (cy - y) * k);
  const V: Pt[] = [S(0, 0), S(c, 0), S(cx, cy)];
  const at = (i: number) => V[i]!;
  const others = (i: number): [Pt, Pt] => [at((i + 1) % 3), at((i + 2) % 3)];
  const centroid = mul(add(add(at(0), at(1)), at(2)), 1 / 3);

  const out: string[] = [poly(V, true, { w: 2 })];
  const isRight = s.template === "right";

  // angle arcs & labels
  for (let i = 0; i < 3; i++) {
    const [p, q] = others(i);
    const bis = unit(add(unit(sub(p, at(i))), unit(sub(q, at(i)))));
    if (i === 2 && isRight && s.right_angle_mark) out.push(rightMark(at(i), sub(p, at(i)), sub(q, at(i)), 17));
    else if (s.angle_arcs[i]) out.push(angleArc(at(i), p, q, 24));
    const label = s.angle_labels[i] ?? "";
    if (label) out.push(text(add(at(i), mul(bis, 40)), label, { size: 17 }));
  }

  // vertex & side labels
  for (let i = 0; i < 3; i++) {
    const dir = unit(sub(at(i), centroid));
    out.push(text(add(at(i), mul(dir, 18)), s.vertex_labels[i] ?? "", { size: 18 }));
    const [p, q] = others(i);
    const m = mid(p, q);
    const outward = unit(sub(m, at(i)));
    out.push(text(add(m, mul(outward, 16)), s.side_labels[i] ?? "", { size: 17 }));
  }

  // altitude
  if (s.altitude) {
    const i = IDX[s.altitude];
    const [p, q] = others(i);
    const pq = sub(q, p);
    const t = ((at(i).x - p.x) * pq.x + (at(i).y - p.y) * pq.y) / (pq.x * pq.x + pq.y * pq.y);
    const foot = add(p, mul(pq, t));
    if (t < 0) out.push(line(p, foot, { w: 1.2, dashed: true }));
    if (t > 1) out.push(line(q, foot, { w: 1.2, dashed: true }));
    out.push(line(at(i), foot, { w: 1.4, dashed: true }));
    const along = t > 0.5 ? sub(p, foot) : sub(q, foot);
    out.push(rightMark(foot, sub(at(i), foot), along, 13));
    const n = unit(pt(-(foot.y - at(i).y), foot.x - at(i).x));
    out.push(text(add(mid(at(i), foot), mul(n, 14)), `m_${LOWER[i]}`, { size: 16 }));
  }

  if (s.median) {
    const i = IDX[s.median];
    const [p, q] = others(i);
    const m = mid(p, q);
    out.push(line(at(i), m, { w: 1.2 }), dot(m, 2.4));
    const n = unit(pt(-(m.y - at(i).y), m.x - at(i).x));
    out.push(text(add(mid(at(i), m), mul(n, -14)), `s_${LOWER[i]}`, { size: 16 }));
  }

  if (s.bisector) {
    const i = IDX[s.bisector];
    const [p, q] = others(i);
    const lp = len(sub(p, at(i)));
    const lq = len(sub(q, at(i)));
    const d = add(p, mul(sub(q, p), lp / (lp + lq)));
    out.push(line(at(i), d, { w: 1.2 }));
    const n = unit(pt(-(d.y - at(i).y), d.x - at(i).x));
    out.push(text(add(mid(at(i), d), mul(n, 14)), `f_${s.angle_labels[i] || GREEK[i]}`, { size: 16 }));
  }

  let box = { minX: -40, minY: -40, maxX: (maxX - minX) * k + 40, maxY: cy * k + 40 };

  if (s.circumcircle) {
    const [A, B, C] = V as [Pt, Pt, Pt];
    const d = 2 * (A.x * (B.y - C.y) + B.x * (C.y - A.y) + C.x * (A.y - B.y));
    const sq = (p: Pt) => p.x * p.x + p.y * p.y;
    const o = pt(
      (sq(A) * (B.y - C.y) + sq(B) * (C.y - A.y) + sq(C) * (A.y - B.y)) / d,
      (sq(A) * (C.x - B.x) + sq(B) * (A.x - C.x) + sq(C) * (B.x - A.x)) / d,
    );
    const R = len(sub(A, o));
    out.push(`<circle cx="${o.x}" cy="${o.y}" r="${R}" fill="none" stroke="#000" stroke-width="1.3"/>`, dot(o, 2.4));
    box = { minX: Math.min(box.minX, o.x - R - 12), minY: Math.min(box.minY, o.y - R - 12), maxX: Math.max(box.maxX, o.x + R + 12), maxY: Math.max(box.maxY, o.y + R + 12) };
  }

  if (s.incircle) {
    const la = len(sub(at(1), at(2)));
    const lb = len(sub(at(0), at(2)));
    const lc = len(sub(at(0), at(1)));
    const per = la + lb + lc;
    const o = mul(add(add(mul(at(0), la), mul(at(1), lb)), mul(at(2), lc)), 1 / per);
    const sp = per / 2;
    const r = Math.sqrt(((sp - la) * (sp - lb) * (sp - lc)) / sp);
    out.push(`<circle cx="${o.x}" cy="${o.y}" r="${r}" fill="none" stroke="#000" stroke-width="1.3"/>`, dot(o, 2.4));
  }

  const names = { right: "Derékszögű háromszög", general: "Háromszög", isosceles: "Egyenlő szárú háromszög", equilateral: "Egyenlő oldalú háromszög" };
  return doc(box, out.join(""), names[s.template]);
}
