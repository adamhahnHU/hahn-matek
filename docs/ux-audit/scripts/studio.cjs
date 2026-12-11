const { open, shot, scrollShots } = require('./lib.cjs');
(async()=>{
const { b, p } = await open();
const dlg = '[role="dialog"]';
const openStudio = async () => { await p.evaluate(() => window.__openDiagramStudio(null)); await p.waitForTimeout(800); };
const back = async () => { await p.getByRole('button', { name: 'Másik ábratípus' }).click(); await p.waitForTimeout(400); };
await openStudio();
if (process.env.PRESETS_ONLY) { /* skip */ } else {
await shot(p, 'C01-studio-gallery');
await scrollShots(p, `${dlg} .overflow-y-auto`, 'C01-studio-gallery');
await p.getByPlaceholder('Például: kördiagram, trapéz, gráf').fill('trapéz');
await shot(p, 'C02-studio-gallery-search');
await p.getByPlaceholder('Például: kördiagram, trapéz, gráf').fill('');
const kinds = { coordinate: 'Koordináta-rendszer és függvények', triangle: 'Háromszögek', shape: 'Négyszögek és testek', venn: 'Halmazábrák (Venn)', number_line: 'Számegyenes', chart: 'Statisztikai diagramok', graph: 'Gráfok', geometry: 'Síkgeometriai szerkesztés', tree: 'Valószínűségi fa' };
let n = 10;
for (const [k, label] of Object.entries(kinds)) {
  await p.locator(dlg).getByRole('button', { name: label }).first().click();
  await p.waitForTimeout(1500);
  const nm = `C${n}-studio-${k}-default`;
  await shot(p, nm);
  await scrollShots(p, `${dlg} form`, nm, 5);
  await back(); n++;
}
}
const presets = ['Parabola','Szakaszonként megadott függvény','Görbe megadott pontokon át','Út–idő grafikon','Kördiagram','Hisztogram','Doboz-ábra','Pontdiagram','Vonaldiagram','Kör (6 csúcs)','Teljes gráf (5 csúcs)','Úthálózat távolságokkal','Pénzfeldobás kétszer','Golyóhúzás visszatevés nélkül','Kockadobás: hatos / nem hatos, háromszor','Trapéz magassággal és átlóval','Húrtrapéz egyenlő szárakkal','Húrnégyszög körbe írva','Érintő külső pontból','Szabályos hatszög átlókkal','Háromszög párhuzamos szelővel','Házikó (négyzet és tető)','Paralelogramma átlókkal','Rombusz átlókkal','Térképvázlat (irány és távolság)','Vektorok egy négyzetben','Vektorok szabályos hatszögben','Vektorösszeadás paralelogrammával','Vektorösszeadás háromszöggel'];
let i = 1;
const start = +(process.env.START||1);
for (const pr of presets) {
  if (i < start) { i++; continue; }
  const btn = p.locator(dlg).getByRole('button', { name: pr, exact: true }).first();
  if (!(await btn.count())) { console.log('MISSING preset', pr); continue; }
  await btn.scrollIntoViewIfNeeded(); await btn.click();
  await p.waitForTimeout(1500);
  if (!(await p.getByRole('button', { name: 'Másik ábratípus' }).count())) { console.log('FAILED preset', pr); await shot(p, `C3${String(i).padStart(2,'0')}-preset-FAILED`); i++; continue; }
  await shot(p, `C3${String(i).padStart(2,'0')}-preset-${pr.replace(/[^a-zA-Z0-9áéíóöőúüűÁÉÍÓÖŐÚÜŰ]+/g,'_')}`);
  await back(); i++;
}
await b.close();
})();
