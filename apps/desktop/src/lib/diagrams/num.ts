/**
 * Hungarian number entry and display for the Diagram Studio forms (decimal comma, typographic minus).
 * Pure functions — no UI, no math normalization (that lives in Rust); this only reads/writes numeric field text.
 */

export interface NumOptions {
  /** Accept and show multiples of π (`2π`, `π/2`, `−3π/4`). */
  pi?: boolean;
  /** Maximum decimals shown (default 4). */
  maxDecimals?: number;
}

const MINUS = "−";

/** Removes spaces (incl. no-break / thin spaces) and unifies minus signs to ASCII `-`. */
function clean(text: string): string {
  return text
    .replace(/[\s\u00a0\u202f\u2009]/g, "")
    .replace(/[\u2212\u2013\u2012]/g, "-");
}

const PLAIN = /^[+-]?(\d+([.,]\d*)?|[.,]\d+)$/;
const PI_FORM = /^([+-]?)(\d+(?:[.,]\d+)?)?(?:π|pi)(?:\/(\d+(?:[.,]\d+)?))?$/i;

/**
 * Parses `"2,5"`, `"−3"`, `"-0.5"`, `",5"` (and with `pi`: `"2π"`, `"π/2"`, `"-3pi/4"`).
 * Returns `null` for empty or unreadable input (e.g. `"1,2,3"`, `"abc"`).
 */
export function parseHu(text: string, opts: NumOptions = {}): number | null {
  const t = clean(text);
  if (t === "") return null;
  if (PLAIN.test(t)) {
    const n = Number(t.replace(",", "."));
    return Number.isFinite(n) ? n : null;
  }
  if (opts.pi) {
    const m = PI_FORM.exec(t);
    if (m) {
      const sign = m[1] === "-" ? -1 : 1;
      const coef = m[2] ? Number(m[2].replace(",", ".")) : 1;
      const den = m[3] ? Number(m[3].replace(",", ".")) : 1;
      if (!den) return null;
      return (sign * coef * Math.PI) / den;
    }
  }
  return null;
}

function gcd(a: number, b: number): number {
  return b === 0 ? a : gcd(b, a % b);
}

/** `k·π/den` text for a value that is a multiple of π/12, else `null`. */
function piText(value: number): string | null {
  if (value === 0) return null;
  const twelfths = (value / Math.PI) * 12;
  const k = Math.round(twelfths);
  if (Math.abs(twelfths - k) > 1e-6) return null;
  const g = gcd(Math.abs(k), 12);
  const num = Math.abs(k) / g;
  const den = 12 / g;
  const sign = k < 0 ? MINUS : "";
  return `${sign}${num === 1 ? "" : num}π${den === 1 ? "" : `/${den}`}`;
}

/** `2.5` → `"2,5"`, `-3` → `"−3"`, `1/3` → `"0,3333"`; with `pi`, `2π` → `"2π"`. Non-finite → `""`. */
export function formatHu(value: number, opts: NumOptions = {}): string {
  if (!Number.isFinite(value)) return "";
  if (opts.pi) {
    const p = piText(value);
    if (p) return p;
  }
  const decimals = opts.maxDecimals ?? 4;
  const factor = 10 ** decimals;
  let rounded = Math.round(value * factor) / factor;
  if (Object.is(rounded, -0)) rounded = 0;
  const abs = Math.abs(rounded);
  const body = abs
    .toFixed(decimals)
    .replace(/\.?0+$/, "")
    .replace(".", ",");
  return rounded < 0 ? `${MINUS}${body}` : body;
}

/** Fills `{name}` placeholders in an i18n template. */
export function fill(
  template: string,
  vars: Record<string, string | number>,
): string {
  return template.replace(/\{(\w+)\}/g, (whole, key: string) => {
    const v = vars[key];
    return v === undefined ? whole : String(v);
  });
}
