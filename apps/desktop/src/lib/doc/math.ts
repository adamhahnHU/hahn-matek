/**
 * Static math rendering (ADR-003): canonical LaTeX → MathLive markup, cached per formula.
 * The LaTeX string itself is NEVER shown (INV-01): if a formula cannot be rendered, callers get `null` and show a
 * neutral "képlet" placeholder. `mathlive/static.css` brings the layout CSS and the bundled KaTeX fonts, which Vite
 * copies into the build — fully offline.
 */
import "mathlive/static.css";

import { convertLatexToMarkup, validateLatex } from "mathlive";

const MAX_CACHE = 4000;
const cache = new Map<string, string | null>();

export function mathMarkup(latex: string, display = false): string | null {
  const key = (display ? "D\u0000" : "I\u0000") + latex;
  const hit = cache.get(key);
  if (hit !== undefined) return hit;
  let out: string | null = null;
  const src = latex.trim();
  if (src !== "") {
    try {
      // Canonical math uses `\operatorname{tg}` / `\operatorname{ctg}`, which MathLive renders natively.
      if (validateLatex(src).length === 0) {
        out = convertLatexToMarkup(src, { defaultMode: display ? "math" : "inline-math" }) || null;
      }
    } catch {
      out = null;
    }
  }
  if (cache.size >= MAX_CACHE) cache.clear();
  cache.set(key, out);
  return out;
}
