const { open, shot, scrollShots } = require('./lib.cjs');
const dlg = '[role="dialog"]';
const safe = s => s.replace(/[^a-zA-Z0-9áéíóöőúüűÁÉÍÓÖŐÚÜŰ]+/g,'_');
(async()=>{
const { b, p } = await open();
const D = () => p.locator(dlg);
const F = () => p.locator(`${dlg} form`);
const kind = async (label) => {
  await p.reload(); await p.waitForTimeout(1500);
  await p.evaluate(() => window.__openDiagramStudio(null)); await p.waitForTimeout(600);
  await D().getByRole('button', { name: label }).first().click(); await p.waitForTimeout(1200);
};
const scrollToBottom = async () => { await F().evaluate(f => f.scrollTop = f.scrollHeight); await p.waitForTimeout(400); };
const scrollToText = async (t) => { await F().getByText(t, { exact: true }).first().scrollIntoViewIfNeeded(); };
const step = async (name, fn) => { try { await fn(); } catch (e) { console.log('FAIL', name, e.message.split('\n')[0]); } };

// Coordinate
await step('coord', async () => {
  await kind('Koordináta-rendszer és függvények');
  for (const fam of ['Másodfokú','Négyzetgyök','Szinusz','Exponenciális','Logaritmus','Szakaszonként megadott','Pontokon átmenő görbe']) {
    await F().locator('#fam-0').selectOption({ label: fam }); await p.waitForTimeout(1200);
    await F().locator('#fam-0').scrollIntoViewIfNeeded();
    await shot(p, `C40-coord-family-${safe(fam)}`);
  }
  await F().locator('#fam-0').selectOption({ label: 'Másodfokú' }); await p.waitForTimeout(800);
  await F().getByRole('checkbox', { name: /Értelmezési tartomány/ }).first().check().catch(()=>{});
  await p.waitForTimeout(800); await F().locator('#fam-0').scrollIntoViewIfNeeded();
  await shot(p, 'C41-coord-domain-restricted');
  for (const a of ['Függvény hozzáadása','Pont hozzáadása','Egyenes hozzáadása','Szakasz hozzáadása','Sokszög hozzáadása','Kör hozzáadása','Vektor hozzáadása']) {
    await F().getByRole('button', { name: a }).click(); await p.waitForTimeout(600);
  }
  await p.waitForTimeout(1200);
  await scrollToText('Kiemelt pontok'); await shot(p, 'C42-coord-objects-added-1');
  await scrollToBottom(); await shot(p, 'C42-coord-objects-added-2');
  // error state
  await F().evaluate(f => f.scrollTop = 0);
  const xmin = F().locator('input').first(); await xmin.fill('10'); await xmin.press('Tab'); await p.waitForTimeout(1500);
  await shot(p, 'C43-coord-error-state');
  // discard confirm
  await D().getByRole('button', { name: 'Bezárás' }).click(); await p.waitForTimeout(500);
  await shot(p, 'C44-studio-discard-confirm');
});
// Triangle
await step('tri', async () => {
  await kind('Háromszögek');
  for (const t of ['Általános','Egyenlő szárú','Egyenlő oldalú']) { await F().getByRole('radio', { name: t }).or(F().getByRole('button', { name: t })).first().click(); await p.waitForTimeout(1200); await shot(p, `C45-triangle-${safe(t)}`); }
  await scrollToText('Nevezetes vonalak');
  const btns = F().getByRole('radio', { name: 'A csúcsból' }).or(F().getByRole('button', { name: 'A csúcsból' }));
  const n = await btns.count(); for (let i = 0; i < n; i++) { await btns.nth(i).click(); await p.waitForTimeout(400); }
  await p.waitForTimeout(1200); await shot(p, 'C46-triangle-lines-circles');
  await scrollToBottom(); await shot(p, 'C46-triangle-student-blanks');
});
// Shapes
await step('shape', async () => {
  await kind('Négyszögek és testek');
  const names = ['Paralelogramma','Trapéz','Rombusz','Deltoid','Téglalap','Kocka','Téglatest','Henger','Gúla (négyzet alapú)','Kúp','Gömb','Szabályos hasáb','Szabályos gúla','Szabályos tetraéder','Sarokgúla (három derékszög)','Csonka kúp','Csonka gúla','Félgömb'];
  let i = 0;
  for (const nm of names) {
    const r = F().getByRole('radio', { name: nm, exact: true }).or(F().getByRole('button', { name: nm, exact: true })).or(F().getByText(nm, { exact: true }));
    if (!(await r.count())) { console.log('no shape', nm); continue; }
    await r.first().click(); await p.waitForTimeout(1200); await F().evaluate(f => f.scrollTop = 0);
    await shot(p, `C47-shape-${String(i++).padStart(2,'0')}-${safe(nm)}`);
  }
  await F().getByText('Kocka', { exact: true }).first().click(); await p.waitForTimeout(800);
  await F().getByRole('radio', { name: 'Átlós metszet' }).or(F().getByRole('button', { name: 'Átlós metszet' })).first().click(); await p.waitForTimeout(1200);
  await scrollToBottom(); await shot(p, 'C48-shape-cube-section');
});
// Venn
await step('venn', async () => {
  await kind('Halmazábrák (Venn)');
  await F().getByRole('button', { name: 'A ∩ B' }).click().catch(()=>{}); await p.waitForTimeout(1200);
  await shot(p, 'C49-venn-2-shaded');
  await F().getByText('3 halmazos (A, B, C)').click(); await p.waitForTimeout(1200);
  await shot(p, 'C49-venn-3-sets');
  // click a region in preview
  const reg = D().locator('section svg [role=button], section svg path[tabindex], section [data-region]').first();
  if (await reg.count()) { await reg.click(); await p.waitForTimeout(1000); }
  await shot(p, 'C49-venn-3-region-clicked');
  await scrollToBottom(); await shot(p, 'C49-venn-elements');
  for (const l of ['Egymásba ágyazott','Különállók']) { await F().getByText(l, { exact: true }).click(); await p.waitForTimeout(1200); await F().evaluate(f => f.scrollTop = 0); await shot(p, `C49-venn-layout-${safe(l)}`); }
});
// Number line
await step('nl', async () => {
  await kind('Számegyenes');
  await F().getByRole('button', { name: 'Intervallum hozzáadása' }).click(); await F().getByRole('button', { name: 'Pont hozzáadása' }).click(); await p.waitForTimeout(1200);
  await scrollToText('Intervallumok'); await shot(p, 'C50-numberline-added');
  await scrollToBottom(); await shot(p, 'C50-numberline-student');
});
// Chart
await step('chart', async () => {
  await kind('Statisztikai diagramok');
  for (const t of ['Csoportosított oszlopdiagram','Hisztogram','Kördiagram','Vonaldiagram','Pontdiagram','Doboz-ábra']) {
    await F().getByLabel('Diagram fajtája').selectOption({ label: t }); await p.waitForTimeout(1300); await F().evaluate(f => f.scrollTop = 0);
    await shot(p, `C51-chart-${safe(t)}`);
  }
  await F().getByLabel('Diagram fajtája').selectOption({ label: 'Oszlopdiagram' }); await p.waitForTimeout(800);
  for (const [i, o] of ['Csak a tengelyek és a beosztás – a diák rajzolja be az adatokat','Az értékek helyén üres keret – a diák olvassa le őket'].entries()) {
    await F().locator('#chart-blank, [id$="chart-blank"]').first().selectOption({ label: o }).catch(async () => { await F().locator('select').nth(1).selectOption({ label: o }); });
    await p.waitForTimeout(1300); await shot(p, `C52-chart-student-mode-${i+1}`);
  }
});
// Graph
await step('graph', async () => {
  await kind('Gráfok');
  const pts = D().locator('section [role=button]');
  console.log('graph points', await pts.count());
  if (await pts.count()) { await pts.first().click(); await p.waitForTimeout(800); }
  await shot(p, 'C53-graph-vertex-selected');
  await F().getByText('Gráf a fokszámokból').click(); await p.waitForTimeout(1200); await shot(p, 'C53-graph-from-degrees');
  await scrollToBottom(); await F().getByText('Név karikában').click(); await p.waitForTimeout(1200); await shot(p, 'C53-graph-layout-circled');
});
// Geometry
await step('geo', async () => {
  await kind('Síkgeometriai szerkesztés');
  for (const t of ['Pont','Szakasz','Kör','Szög jelölése','Derékszög','Felezőpont','Merőleges talppontja','Méretvonal']) {
    await F().getByRole('radio', { name: t, exact: true }).or(F().getByRole('button', { name: t, exact: true })).first().click(); await p.waitForTimeout(500);
    await scrollToText('Új elem'); await shot(p, `C54-geo-tool-${safe(t)}`);
  }
  await F().getByLabel('További eszközök').selectOption({ label: 'Körív' }).catch(()=>{}); await p.waitForTimeout(500);
  await scrollToText('Új elem'); await shot(p, 'C54-geo-tool-more-Korív');
  const pts = D().locator('section [role=button]');
  console.log('geo points', await pts.count());
  if (await pts.count()) { await pts.nth(1).click(); await p.waitForTimeout(800); }
  await shot(p, 'C55-geo-point-selected');
  await scrollToText('Pontok'); await shot(p, 'C55-geo-points-list');
  await scrollToBottom(); await shot(p, 'C55-geo-bottom');
});
await b.close();
// Wide
const w = await open(2560, 1080);
for (const [l, n] of [['Koordináta-rendszer és függvények','coordinate'],['Síkgeometriai szerkesztés','geometry'],['Statisztikai diagramok','chart']]) {
  await w.p.evaluate(() => window.__openDiagramStudio(null)); await w.p.waitForTimeout(600);
  await w.p.locator(dlg).getByRole('button', { name: l }).first().click(); await w.p.waitForTimeout(1500);
  await shot(w.p, `C60-wide2560-${n}`);
  await w.p.reload(); await w.p.waitForTimeout(1500);
}
await w.p.evaluate(() => window.__openDiagramStudio(null)); await shot(w.p, 'C60-wide2560-gallery', { wait: 1000 });
await w.b.close();
})();
