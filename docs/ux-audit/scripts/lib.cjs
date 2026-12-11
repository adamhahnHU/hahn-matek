const { chromium } = require('playwright');
const OUT = process.env.OUT || require('path').resolve(__dirname, '../img') + '/';
exports.OUT = OUT;
exports.open = async (w=1920,h=1080) => {
  const b = await chromium.launch();
  const p = await b.newPage({ viewport: { width: w, height: h } });
  p.on('pageerror', e => console.log('PAGEERR', e.message));
  await p.goto('http://localhost:1420/'); await p.waitForTimeout(2500);
  return { b, p };
};
exports.shot = async (p, name, opts={}) => { await p.waitForTimeout(opts.wait ?? 700); await p.screenshot({ path: OUT + name + '.png', ...opts.s }); console.log('shot', name); };
// screenshot a scrollable element in pages
exports.scrollShots = async (p, sel, name, max=4) => {
  const el = p.locator(sel).first();
  const info = await el.evaluate(e => ({ sh: e.scrollHeight, ch: e.clientHeight }));
  const pages = Math.min(max, Math.ceil(info.sh / Math.max(1, info.ch - 80)));
  for (let i = 1; i < pages; i++) {
    await el.evaluate((e, i) => e.scrollTop = i * (e.clientHeight - 80), i);
    await exports.shot(p, `${name}-scroll${i}`, { wait: 500 });
  }
  await el.evaluate(e => e.scrollTop = 0);
  return pages;
};
// Builds: one problem with text, formula and a) b) c) list; editor in full mode; editing finished.
exports.basicProblem = async (p, { full = true, list = true } = {}) => {
  await p.getByRole('button',{name:'+ Üres feladat hozzáadása'}).first().click(); await p.waitForTimeout(800);
  if (full) { await p.locator('main').getByRole('button',{name:'Teljes'}).nth(1).click(); await p.waitForTimeout(600);
    await p.getByText('Üres feladat — kattints ide').first().click(); await p.waitForTimeout(600); }
  const ed = p.locator('.ProseMirror').first(); await ed.click();
  await p.keyboard.type('Adott az f(x) függvény: ');
  await p.getByRole('button',{name:'Képlet', exact:true}).click(); await p.waitForTimeout(400);
  await p.keyboard.type('f(x)=x^2-4x+3', {delay: 25}); await p.keyboard.press('Escape'); await p.waitForTimeout(300);
  await ed.click({ position: { x: 5, y: 5 } }); await p.keyboard.press('End');
  if (list) {
    await p.keyboard.press('Enter'); await p.getByRole('button',{name:'a), b) lista'}).click();
    await p.keyboard.type('Határozd meg a zérushelyeket!'); await p.keyboard.press('Enter');
    await p.keyboard.type('Ábrázold a függvényt!'); await p.keyboard.press('Enter');
    await p.keyboard.type('Melyik állítás igaz?');
  }
  await p.getByRole('button',{name:'Kész', exact:true}).click(); await p.waitForTimeout(700);
  const pts = p.locator('[data-item-id] input:not([type=checkbox])').first(); if (await pts.count()) { await pts.fill('6'); await pts.press('Tab'); }
  await p.waitForTimeout(400);
};
