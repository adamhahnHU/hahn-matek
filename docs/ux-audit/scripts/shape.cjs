const { open, shot } = require('./lib.cjs');
const dlg = '[role="dialog"]';
const safe = s => s.replace(/[^a-zA-Z0-9áéíóöőúüűÁÉÍÓÖŐÚÜŰ]+/g,'_');
(async()=>{
const { b, p } = await open();
const F = () => p.locator(`${dlg} form`);
await p.evaluate(() => window.__openDiagramStudio(null)); await p.waitForTimeout(600);
await p.locator(dlg).getByRole('button', { name: 'Négyszögek és testek' }).first().click(); await p.waitForTimeout(1200);
const names = ['Paralelogramma','Trapéz','Rombusz','Deltoid','Téglalap','Kocka','Henger','Gúla (négyzet alapú)','Kúp','Gömb','Szabályos hasáb','Szabályos gúla','Szabályos tetraéder','Sarokgúla (három derékszög)','Csonka kúp','Csonka gúla','Félgömb'];
let i = 0;
for (const nm of names) {
  const r = F().locator('[role=radio], button, label').filter({ hasText: nm }).first();
  try { await r.click({ timeout: 4000 }); } catch(e) { console.log('no', nm, await F().locator('[role=radiogroup]').first().innerHTML().then(h=>h.slice(0,400))); break; }
  await p.waitForTimeout(1200); await F().evaluate(f => f.scrollTop = 0);
  await shot(p, `C47-shape-${String(i++).padStart(2,'0')}-${safe(nm)}`);
}
await F().locator('[role=radio], button').filter({ hasText: 'Kocka' }).first().click(); await p.waitForTimeout(800);
await F().locator('[role=radio], button').filter({ hasText: 'Átlós metszet' }).first().click(); await p.waitForTimeout(1200);
await F().evaluate(f => f.scrollTop = f.scrollHeight); await shot(p, 'C48-shape-cube-section');
await b.close();
})();
