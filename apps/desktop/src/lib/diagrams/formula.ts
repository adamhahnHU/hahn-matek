/**
 * Function families for builder A: coefficient fields, defaults, and the human-readable formula
 * (`f(x) = 2x − 3`) shown in the form and drawn next to the curve by the demo renderer.
 */
import type { FunctionFamily } from "../bindings/FunctionFamily";
import { formatHu } from "./num";

export type FamilyType = FunctionFamily["type"];

export const FAMILY_TYPES: FamilyType[] = ["linear", "quadratic", "sqrt", "abs", "reciprocal", "sin", "cos", "exp", "log"];

/** Coefficient keys in template order (`m·x + b` → `m`, `b`). Labels are exactly these letters. */
export const FAMILY_FIELDS: Record<FamilyType, string[]> = {
  linear: ["m", "b"],
  quadratic: ["a", "b", "c"],
  sqrt: ["a", "h", "k"],
  abs: ["a", "h", "k"],
  reciprocal: ["a", "h", "k"],
  sin: ["a", "b", "c", "d"],
  cos: ["a", "b", "c", "d"],
  exp: ["base", "a", "h", "k"],
  log: ["base", "a", "h", "k"],
};

/** A pleasant starting curve for each family. */
export function defaultFamily(type: FamilyType): FunctionFamily {
  switch (type) {
    case "linear":
      return { type, m: 2, b: -3 };
    case "quadratic":
      return { type, a: 1, b: 0, c: -4 };
    case "sqrt":
      return { type, a: 1, h: 0, k: 0 };
    case "abs":
      return { type, a: 1, h: 1, k: 0 };
    case "reciprocal":
      return { type, a: 1, h: 0, k: 0 };
    case "sin":
    case "cos":
      return { type, a: 1, b: 1, c: 0, d: 0 };
    case "exp":
      return { type, base: 2, a: 1, h: 0, k: 0 };
    case "log":
      return { type, base: 2, a: 1, h: 0, k: 0 };
  }
}

/** Changes the family; keeps coefficients that mean the same thing (`a`, `h`, `k` …) where sensible. */
export function switchFamily(current: FunctionFamily, type: FamilyType): FunctionFamily {
  if (current.type === type) return current;
  const next = defaultFamily(type) as Record<string, number | string>;
  const cur = current as unknown as Record<string, number | string>;
  const sameShape = (g: FamilyType[]) => g.includes(current.type) && g.includes(type);
  if (sameShape(["sqrt", "abs", "reciprocal", "exp", "log"])) {
    for (const k of ["a", "h", "k", "base"]) if (k in cur && k in next) next[k] = cur[k] as number;
  } else if (sameShape(["sin", "cos"])) {
    for (const k of ["a", "b", "c", "d"]) next[k] = cur[k] as number;
  }
  return next as unknown as FunctionFamily;
}

export function getCoef(f: FunctionFamily, key: string): number {
  const v = (f as unknown as Record<string, unknown>)[key];
  return typeof v === "number" ? v : 0;
}

export function setCoef(f: FunctionFamily, key: string, value: number): FunctionFamily {
  return { ...f, [key]: value } as FunctionFamily;
}

/** Fields whose values read naturally as multiples of π (phase shift of sin/cos). */
export function coefUsesPi(type: FamilyType, key: string): boolean {
  return (type === "sin" || type === "cos") && key === "c";
}

// ---------------------------------------------------------------- formula text

export type SegKind = "normal" | "sup" | "sub";
export interface Seg {
  text: string;
  kind: SegKind;
}

interface Term {
  neg: boolean;
  segs: Seg[];
}

const MINUS = "−";
const n = (text: string): Seg => ({ text, kind: "normal" });

function num(v: number, pi = false): string {
  return formatHu(Math.abs(v), { pi, maxDecimals: 3 });
}

/** `x`, `x − 2`, `x + 3`. */
function shifted(h: number, pi = false): string {
  if (h === 0) return "x";
  return h > 0 ? `x ${MINUS} ${num(h, pi)}` : `x + ${num(h, pi)}`;
}

/** Coefficient times a body: `2x`, `−x`, `0,5·sin(x)`. */
function coefTerm(coef: number, body: Seg[], dot: boolean): Term | null {
  if (coef === 0) return null;
  const abs = Math.abs(coef);
  const segs = abs === 1 ? body : [n(num(abs) + (dot ? " · " : "")), ...body];
  return { neg: coef < 0, segs };
}

function constTerm(c: number): Term | null {
  return c === 0 ? null : { neg: c < 0, segs: [n(num(c))] };
}

function join(terms: (Term | null)[]): Seg[] {
  const list = terms.filter((t): t is Term => t !== null);
  if (list.length === 0) return [n("0")];
  const out: Seg[] = [];
  list.forEach((t, i) => {
    if (i === 0) {
      if (t.neg) out.push(n(MINUS));
    } else out.push(n(t.neg ? ` ${MINUS} ` : " + "));
    out.push(...t.segs);
  });
  return merge(out);
}

/** Merges adjacent segments of the same kind. */
function merge(segs: Seg[]): Seg[] {
  const out: Seg[] = [];
  for (const s of segs) {
    const last = out[out.length - 1];
    if (last && last.kind === s.kind) last.text += s.text;
    else if (s.text) out.push({ ...s });
  }
  return out;
}

function trigInner(b: number, c: number): string {
  if (b === 1) return shifted(c, true);
  const bTxt = b === -1 ? MINUS : (b < 0 ? MINUS : "") + num(b);
  return c === 0 ? `${bTxt}x` : `${bTxt}(${shifted(c, true)})`;
}

function isClose(a: number, b: number): boolean {
  return Math.abs(a - b) < 1e-9;
}

/** Right-hand side of the formula as segments (superscripts/subscripts kept apart for rendering). */
export function formulaRhs(f: FunctionFamily): Seg[] {
  switch (f.type) {
    case "linear":
      return join([coefTerm(f.m, [n("x")], false), constTerm(f.b)]);
    case "quadratic":
      return join([coefTerm(f.a, [n("x²")], false), coefTerm(f.b, [n("x")], false), constTerm(f.c)]);
    case "sqrt": {
      const body = f.h === 0 ? "√x" : `√(${shifted(f.h)})`;
      return join([coefTerm(f.a, [n(body)], false), constTerm(f.k)]);
    }
    case "abs":
      return join([coefTerm(f.a, [n(`|${shifted(f.h)}|`)], false), constTerm(f.k)]);
    case "reciprocal": {
      if (f.a === 0) return join([constTerm(f.k)]);
      const den = f.h === 0 ? "x" : `(${shifted(f.h)})`;
      return join([{ neg: f.a < 0, segs: [n(`${num(f.a)}/${den}`)] }, constTerm(f.k)]);
    }
    case "sin":
    case "cos": {
      if (f.b === 0) return join([constTerm(f.a * (f.type === "sin" ? 0 : 1) + f.d)]);
      return join([coefTerm(f.a, [n(`${f.type}(${trigInner(f.b, f.c)})`)], true), constTerm(f.d)]);
    }
    case "exp": {
      const base = isClose(f.base, Math.E) ? "e" : num(f.base);
      const exponent = f.h === 0 ? "x" : shifted(f.h);
      return join([coefTerm(f.a, [n(base), { text: exponent, kind: "sup" }], true), constTerm(f.k)]);
    }
    case "log": {
      const arg = `(${shifted(f.h)})`;
      let body: Seg[];
      if (isClose(f.base, Math.E)) body = [n(`ln${arg}`)];
      else if (isClose(f.base, 10)) body = [n(`lg${arg}`)];
      else body = [n("log"), { text: num(f.base), kind: "sub" }, n(arg)];
      return join([coefTerm(f.a, body, true), constTerm(f.k)]);
    }
  }
}

/** `[f(x) = ] 2x − 3` as segments. */
export function formulaSegs(name: string, f: FunctionFamily): Seg[] {
  const head = name.trim() ? `${name.trim()}(x) = ` : "y = ";
  return merge([n(head), ...formulaRhs(f)]);
}

/** Plain text (superscripts written as `^(…)`, subscripts inline) — for tests and alt text. */
export function formulaText(name: string, f: FunctionFamily): string {
  return formulaSegs(name, f)
    .map((s) => (s.kind === "sup" ? (s.text.length === 1 ? `^${s.text}` : `^(${s.text})`) : s.text))
    .join("");
}

/** Parses the tiny `^{…}` / `_{…}` markup used by the i18n formula templates. */
export function markupSegs(text: string): Seg[] {
  const out: Seg[] = [];
  const re = /([\^_])\{([^}]*)\}/g;
  let last = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last) out.push(n(text.slice(last, m.index)));
    out.push({ text: m[2] ?? "", kind: m[1] === "^" ? "sup" : "sub" });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push(n(text.slice(last)));
  return out;
}

/** Evaluates the family at x (NaN outside the domain). */
export function evaluate(f: FunctionFamily, x: number): number {
  switch (f.type) {
    case "linear":
      return f.m * x + f.b;
    case "quadratic":
      return f.a * x * x + f.b * x + f.c;
    case "sqrt":
      return x - f.h < 0 ? NaN : f.a * Math.sqrt(x - f.h) + f.k;
    case "abs":
      return f.a * Math.abs(x - f.h) + f.k;
    case "reciprocal":
      return x === f.h ? NaN : f.a / (x - f.h) + f.k;
    case "sin":
      return f.a * Math.sin(f.b * (x - f.c)) + f.d;
    case "cos":
      return f.a * Math.cos(f.b * (x - f.c)) + f.d;
    case "exp":
      return f.base <= 0 ? NaN : f.a * f.base ** (x - f.h) + f.k;
    case "log":
      return x - f.h <= 0 || f.base <= 0 || f.base === 1 ? NaN : (f.a * Math.log(x - f.h)) / Math.log(f.base) + f.k;
  }
}
