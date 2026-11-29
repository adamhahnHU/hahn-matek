import { describe, expect, it } from "vitest";

import { hu } from "./hu";

/** Developer jargon that must never reach the teacher (SPEC §7.2, INV-09). */
const FORBIDDEN = [
  /\blatex\b/i,
  /\bjson\b/i,
  /\bsqlite\b/i,
  /\bfts5?\b/i,
  /\bomml\b/i,
  /\btypst\b/i,
  /\bhttp\b/i,
  /\bapi\b/i,
  /\bnull\b/i,
  /\bundefined\b/i,
  /\berror\b/i,
  /\bexception\b/i,
  /\bstack\b/i,
  /\\[a-z]+\{/i, // raw LaTeX commands such as \frac{
];

function collect(value: unknown, path: string, out: [string, string][]): void {
  if (typeof value === "string") out.push([path, value]);
  else if (typeof value === "function") {
    // Call copy functions with one sample number per parameter (e.g. progress(done, total)).
    const fn = value as (...args: number[]) => string;
    out.push([path, String(fn(...Array.from({ length: Math.max(1, fn.length) }, () => 3)))]);
  }
  else if (value && typeof value === "object") {
    for (const [k, v] of Object.entries(value)) collect(v, `${path}.${k}`, out);
  }
}

describe("Hungarian UI copy", () => {
  const strings: [string, string][] = [];
  collect(hu, "hu", strings);

  it("has strings to check", () => {
    expect(strings.length).toBeGreaterThan(10);
  });

  it.each(strings)("%s contains no developer jargon", (_path, text) => {
    for (const pattern of FORBIDDEN) expect(text).not.toMatch(pattern);
  });

  it.each(strings)("%s is not empty or padded", (_path, text) => {
    expect(text.trim()).toBe(text);
    expect(text.length).toBeGreaterThan(0);
  });
});
