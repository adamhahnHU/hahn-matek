const { open, shot, scrollShots } = require('./lib.cjs');
(async()=>{
const { b, p } = await open();
const dlg = '[role="dialog"]';
const back = async () => { await p.getByRole('button', { name: 'Másik ábratípus' }).click(); await p.waitForTimeout(400); };
await p.evaluate(() => window.__openDiagramStudio(null)); await p.waitForTimeout(800);
await p.locator(dlg).getByRole('button', { name: 'Valószínűségi fa' }).first().click(); await p.waitForTimeout(1500);
await shot(p, 'C18-studio-tree-default-PATCHED'); await scrollShots(p, `${dlg} form`, 'C18-studio-tree-default-PATCHED', 4);
await back();
let i=13;
for (const pr of ['Pénzfeldobás kétszer','Golyóhúzás visszatevés nélkül','Kockadobás: hatos / nem hatos, háromszor']) {
  const btn = p.locator(dlg).getByRole('button', { name: pr, exact: true }).first();
  await btn.scrollIntoViewIfNeeded(); await btn.click(); await p.waitForTimeout(1500);
  await shot(p, `C3${i}-preset-${pr.replace(/[^a-zA-Z0-9áéíóöőúüűÁÉÍÓÖŐÚÜŰ]+/g,'_')}-PATCHED`); await back(); i++;
}
await b.close();
})();
