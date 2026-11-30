/** Demo "photographs" of handwritten notebook pages for the Beérkezett fotók mock (plain SVG, no external refs). */

const LINES = [
  "11. Egy háromszög két oldala 7 cm és 9 cm,",
  "az általuk bezárt szög 60°. Mekkora a",
  "harmadik oldal? Számítsd ki a területet is!",
  "",
  "a) cos-tétel: c² = 7² + 9² − 2·7·9·cos 60°",
  "b) T = (7·9·sin 60°) / 2",
];

export function inboxPhotoDataUrl(path: string): string {
  const enhanced = path.includes("enh");
  const bg = enhanced ? "#ffffff" : "#e7e3d9";
  const ink = enhanced ? "#111827" : "#3b4252";
  const rules = Array.from({ length: 12 }, (_, i) => `<line x1="30" y1="${70 + i * 34}" x2="570" y2="${70 + i * 34}" stroke="#9fb4d1" stroke-width="1"/>`).join("");
  const text = LINES.map(
    (l, i) => `<text x="44" y="${62 + i * 34}" font-family="Segoe Script, Comic Sans MS, cursive" font-size="21" fill="${ink}">${l}</text>`,
  ).join("");
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 460" width="600" height="460">` +
    `<rect width="600" height="460" fill="${bg}"/>${rules}${text}` +
    `<g fill="none" stroke="${ink}" stroke-width="2"><path d="M420 380 L520 380 L470 310 Z"/></g>` +
    `<text x="408" y="396" font-family="Segoe Script, cursive" font-size="16" fill="${ink}">7</text>` +
    `<text x="522" y="396" font-family="Segoe Script, cursive" font-size="16" fill="${ink}">9</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}
