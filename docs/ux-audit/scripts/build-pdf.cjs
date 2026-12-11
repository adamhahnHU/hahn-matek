const fs = require('fs'), path = require('path');
const { marked } = require('marked');
const { chromium } = require('playwright');
const DIR = path.resolve(__dirname, '..');
let md = fs.readFileSync(path.join(DIR, 'README.md'), 'utf8');
// replace the appendix pointer with a full embedded gallery
md = md.replace(/## 11\. Appendix: full screenshot index[\s\S]*$/, '');
const files = fs.readdirSync(path.join(DIR, 'img')).sort();
const groups = { A: 'App shell & bank', B: 'Problem editing', C: 'Figure Studio', D: 'Figures in the problem', E: 'Answer spaces', F: 'Sheet-level dialogs', G: 'Settings' };
let html = marked.parse(md);
// main-body images link to their full-size appendix page
html = html.replace(/<img src="img\/([^"]+)" alt="([^"]*)">/g, (m, f) => `<a href="#img-${encodeURIComponent(decodeURIComponent(f))}"><img src="img/${f}"></a>`);
let app = '<h2 class="newpage" id="appendix">11. Appendix: every screenshot, full size</h2><p>Each image in the sections above links here. 1920 × 1080 unless the name says <code>wide2560</code>.</p>';
for (const [k, t] of Object.entries(groups)) {
  const fs_ = files.filter(f => f.startsWith(k));
  app += `<h3 class="newpage">${k} — ${t} (${fs_.length})</h3>`;
  for (const f of fs_) app += `<figure class="full" id="img-${encodeURIComponent(f)}"><img src="img/${encodeURIComponent(f)}"><figcaption>${f}</figcaption></figure>`;
}
const doc = `<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><base href="file://${DIR}/">
<title>Hahn-Matek — current UX/UI audit</title><style>
@page { size: A4 landscape; margin: 12mm 14mm; }
body { font-family: "Atkinson Hyperlegible Next", "Segoe UI", system-ui, sans-serif; font-size: 10.5pt; color: #111827; line-height: 1.45; }
h1 { font-size: 22pt; margin: 0 0 8pt; } h2 { font-size: 16pt; border-bottom: 1px solid #d5dbe3; padding-bottom: 3pt; margin-top: 18pt; page-break-after: avoid; }
h3 { font-size: 12.5pt; page-break-after: avoid; } a { color: #1e4a72; }
blockquote { border-left: 3px solid #1e4a72; margin: 0; padding: 4pt 10pt; background: #f5f7fa; }
code { background: #f5f7fa; padding: 0 3px; border-radius: 3px; font-size: 9pt; }
table { border-collapse: collapse; width: 100%; margin: 6pt 0; page-break-inside: auto; } tr { page-break-inside: avoid; }
th, td { border: 1px solid #d5dbe3; padding: 4pt; vertical-align: top; font-size: 9.5pt; }
td img, p img { max-width: 100%; border: 1px solid #d5dbe3; display: block; margin: 2pt 0; }
p > a > img, p > img { max-height: 150mm; width: auto; }
h2 { page-break-before: always; } h2:first-of-type { page-break-before: avoid; }
.newpage { page-break-before: always; }
figure.full { page-break-inside: avoid; margin: 0 0 6mm; text-align: center; }
figure.full img { max-width: 100%; max-height: 165mm; border: 1px solid #aeb7c2; }
figure.full + figure.full { page-break-before: always; }
figcaption { font-family: monospace; font-size: 9pt; color: #4b5563; margin-top: 2pt; }
</style></head><body>${html}${app}</body></html>`;
fs.writeFileSync(path.join(__dirname, 'audit.html'), doc);
(async () => {
  const b = await chromium.launch(); const p = await b.newPage();
  await p.goto('file://' + path.join(__dirname, 'audit.html'), { waitUntil: 'load' });
  await p.waitForTimeout(1500);
  await p.pdf({ path: path.join(DIR, 'hahn-matek-ux-audit.pdf'), preferCSSPageSize: true, printBackground: true,
    displayHeaderFooter: true, headerTemplate: '<span></span>',
    footerTemplate: '<div style="font-size:8px;width:100%;text-align:center;color:#4b5563">Hahn-Matek UX audit — <span class="pageNumber"></span> / <span class="totalPages"></span></div>',
    margin: { top: '12mm', bottom: '14mm', left: '14mm', right: '14mm' } });
  await b.close();
})();
