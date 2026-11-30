/**
 * Display-only reader of the Markdown-math cells of an official scoring guide (ADR-020). The text is already
 * normalized by the backend (`hm-math-core`); this only splits it into lines, `$…$` / `$$…$$` math, `**bold**`,
 * `*italic*` and `![alt](asset:<id>)` figure lines for rendering. It never rewrites math.
 */

export type MdInline =
  | { t: "text"; text: string; bold: boolean; italic: boolean }
  | { t: "math"; latex: string }
  | { t: "br" };

export type MdBlock =
  | { kind: "p"; inlines: MdInline[] }
  | { kind: "display"; latex: string }
  | { kind: "figure"; id: string; alt: string };

const FIGURE = /^!\[([^\]]*)\]\(asset:([^)\s]+)\)$/;

function inlines(text: string): MdInline[] {
  const out: MdInline[] = [];
  let bold = false;
  let italic = false;
  let buf = "";
  const flush = () => {
    if (buf) out.push({ t: "text", text: buf, bold, italic });
    buf = "";
  };
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "\\" && (text[i + 1] === "$" || text[i + 1] === "*")) {
      buf += text[i + 1];
      i++;
    } else if (c === "$") {
      const end = text.indexOf("$", i + 1);
      if (end < 0) {
        buf += c;
        continue;
      }
      flush();
      out.push({ t: "math", latex: text.slice(i + 1, end) });
      i = end;
    } else if (c === "\n") {
      flush();
      out.push({ t: "br" });
    } else if (c === "*" && text[i + 1] === "*") {
      flush();
      bold = !bold;
      i++;
    } else if (c === "*") {
      flush();
      italic = !italic;
    } else buf += c;
  }
  flush();
  return out;
}

/** Splits one cell into paragraphs, display formulas and figure lines. */
export function parseCell(md: string | null | undefined): MdBlock[] {
  const blocks: MdBlock[] = [];
  if (!md) return blocks;
  let para: string[] = [];
  const flush = () => {
    const text = para.join("\n").trim();
    if (text) blocks.push({ kind: "p", inlines: inlines(text) });
    para = [];
  };
  const lines = md.split("\n");
  for (let k = 0; k < lines.length; k++) {
    const line = (lines[k] ?? "").trim();
    const fig = FIGURE.exec(line);
    if (fig) {
      flush();
      blocks.push({ kind: "figure", alt: fig[1] ?? "", id: fig[2] ?? "" });
    } else if (line.startsWith("$$")) {
      flush();
      let body = line.slice(2);
      while (!body.includes("$$") && k + 1 < lines.length) body += "\n" + (lines[++k] ?? "");
      blocks.push({ kind: "display", latex: body.replace(/\$\$\s*$/, "").trim() });
    } else if (line === "") flush();
    else para.push(line);
  }
  flush();
  return blocks;
}
