const { open, shot, scrollShots } = require('./lib.cjs');
const step = async (name, fn) => { try { await fn(); } catch (e) { console.log('FAIL', name, e.message.split('\n')[0]); } };
(async()=>{
const { b, p } = await open();
const esc = async () => { await p.keyboard.press('Escape'); await p.waitForTimeout(400); };
await step('bank', async () => {
  await shot(p, 'A02-main-split-real-data');
  await p.locator('main').getByRole('button', { name: 'Teljes' }).first().click(); await p.waitForTimeout(600);
  await shot(p, 'A03-bank-full');
  await p.getByRole('button', { name: 'Részletek / Megoldás' }).nth(1).click(); await p.waitForTimeout(800);
  await shot(p, 'A04-bank-problem-details');
  await p.getByRole('button', { name: 'Témakörök' }).click(); await p.waitForTimeout(600); await shot(p, 'A05-bank-topic-tree');
  await p.getByRole('button', { name: 'Témakörök' }).click();
  await p.getByRole('button', { name: 'Érettségi' }).first().click(); await p.waitForTimeout(800); await shot(p, 'A06-bank-erettsegi-tab');
  await p.getByRole('button', { name: 'Minden feladat' }).first().click(); await p.waitForTimeout(500);
  await p.locator('main').getByRole('button', { name: /Osztott nézet/ }).first().click().catch(()=>{}); await p.waitForTimeout(600);
});
await step('newbank', async () => {
  await p.getByRole('button', { name: 'Új feladat' }).click(); await p.waitForTimeout(1000);
  await shot(p, 'A07-bank-new-problem-editor');
  await scrollShots(p, '[role=dialog] .overflow-y-auto', 'A07-bank-new-problem-editor', 3);
  await esc(); if (await p.getByRole('dialog').count()) { await p.getByRole('button', { name: /Elvetés|Bezárás|Mégse/ }).last().click().catch(()=>{}); }
  await p.waitForTimeout(500);
});
await step('copy', async () => {
  await p.reload(); await p.waitForTimeout(2000);
  const withFig = p.locator('article').filter({ hasText: 'ábra' }).first();
  await withFig.getByRole('button', { name: /ÁTMÁSOLÁS A LAPRA/ }).click(); await p.waitForTimeout(1200);
  const second = p.locator('article').filter({ hasText: 'Geometria' }).nth(1);
  await second.getByRole('button', { name: /ÁTMÁSOLÁS A LAPRA/ }).click().catch(()=>{}); await p.waitForTimeout(1200);
  await shot(p, 'A08-sheet-with-bank-problems');
  await p.locator('main').getByRole('button', { name: 'Teljes' }).nth(1).click(); await p.waitForTimeout(800);
  await shot(p, 'A09-sheet-with-bank-problems-full');
  await p.locator('[data-item-id]').first().evaluate(e => e.scrollIntoView({ block: 'start' })); await p.waitForTimeout(400);
  await shot(p, 'A10-bank-problem-on-sheet-detail');
});
await step('header', async () => {
  await p.getByRole('button', { name: 'Fejléc szerkesztése…' }).click(); await p.waitForTimeout(800);
  await shot(p, 'F01-header-dialog'); await esc();
});
await step('sheettype', async () => {
  const sel = p.locator('main select').first(); const opts = await sel.locator('option').allInnerTexts(); console.log('types', opts);
});
await step('solutions', async () => {
  await p.getByRole('tab', { name: 'Modellmegoldás' }).or(p.getByRole('button', { name: 'Modellmegoldás', exact: true })).first().click(); await p.waitForTimeout(800);
  await shot(p, 'F02-model-solution-tab');
  await p.getByRole('tab', { name: 'Feladatsor' }).or(p.getByRole('button', { name: 'Feladatsor', exact: true })).first().click(); await p.waitForTimeout(500);
});
await step('newvariant', async () => {
  await p.getByRole('button', { name: '+ Új változat' }).click(); await p.waitForTimeout(700); await shot(p, 'F03-new-version-menu'); await esc();
});
await step('export', async () => {
  await p.getByRole('button', { name: 'Mentés Wordként (.docx)' }).click(); await p.waitForTimeout(900); await shot(p, 'F04-export-word-dialog'); await esc();
  await p.getByRole('button', { name: 'Nyomtatás / PDF' }).click(); await p.waitForTimeout(2500); await shot(p, 'F05-print-preview');
  await scrollShots(p, '[role=dialog] .overflow-y-auto, [role=dialog] .overflow-auto', 'F05-print-preview', 3); await esc();
});
await step('composer', async () => {
  await p.getByRole('button', { name: 'Összeállítás kérés alapján' }).first().click(); await p.waitForTimeout(900); await shot(p, 'F06-composer-dialog'); await esc();
});
await step('drawers', async () => {
  await p.getByRole('button', { name: 'Korábbi dolgozatok' }).click(); await p.waitForTimeout(800); await shot(p, 'F07-worksheets-drawer'); await esc();
  await p.getByRole('button', { name: /Beérkezett fotók/ }).first().click(); await p.waitForTimeout(800); await shot(p, 'F08-inbox-drawer'); await esc();
  await p.getByRole('button', { name: 'Importálás' }).click(); await p.waitForTimeout(800); await shot(p, 'F09-import-dialog'); await esc();
  await p.getByRole('button', { name: 'Duplikátumok' }).click(); await p.waitForTimeout(1200); await shot(p, 'F10-duplicates'); await esc();
});
await step('settings', async () => {
  await p.getByRole('button', { name: 'Beállítások' }).click(); await p.waitForTimeout(800); await shot(p, 'G01-settings');
  const nav = await p.locator('[role=dialog] nav button, [role=dialog] [role=tab]').allInnerTexts(); console.log('settings nav', nav);
  let i = 2; for (const n of nav) { await p.locator('[role=dialog] nav button, [role=dialog] [role=tab]').filter({ hasText: n }).first().click(); await p.waitForTimeout(800); await shot(p, `G${String(i).padStart(2,'0')}-settings-${n.trim().replace(/[^a-zA-Z0-9áéíóöőúüűÁÉÍÓÖŐÚÜŰ]+/g,'_')}`); i++; }
  await esc();
});
await b.close();
})();
