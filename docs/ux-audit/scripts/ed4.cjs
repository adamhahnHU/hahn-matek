const { open, shot, scrollShots, basicProblem } = require('./lib.cjs');
(async()=>{
const { b, p } = await open();
await basicProblem(p);
const panel = () => p.locator('[role=dialog]:has([data-answer-kind])').first();
await p.getByRole('button', { name: 'Részfeladatonként' }).click(); await p.waitForTimeout(700);
await p.locator('article').first().evaluate(a => a.scrollIntoView({ block: 'start' }));
await shot(p, 'E20-per-part-answer-bar');
const setSlot = async (slot, kind, extra) => {
  await p.locator(`article [data-answer-slot="${slot}"] [data-answer-trigger]`).click(); await p.waitForTimeout(500);
  await panel().locator(`[data-answer-kind="${kind}"]`).click(); await p.waitForTimeout(700);
  if (extra) await extra();
  await p.keyboard.press('Escape'); await p.waitForTimeout(400);
};
await p.locator('article [data-answer-slot="0"] [data-answer-trigger]').click(); await p.waitForTimeout(500);
await shot(p, 'E21-per-part-picker-a');
await p.keyboard.press('Escape'); await p.waitForTimeout(300);
await setSlot('0', 'short_answer');
await setSlot('1', 'coordinate');
await setSlot('2', 'true_false', async () => { await shot(p, 'E22-true-false-editor'); await scrollShots(p, '[role=dialog]:has([data-answer-kind])', 'E22-true-false-editor', 3); });
await setSlot('end', 'none');
await p.locator('article').first().evaluate(a => a.scrollIntoView({ block: 'start' }));
await shot(p, 'E23-per-part-mixed-paper');
await p.evaluate(() => window.scrollBy(0, 400)); 
await p.locator('article').first().evaluate(a => a.parentElement.closest('.overflow-y-auto, .overflow-auto')?.scrollBy(0, 450));
await shot(p, 'E23-per-part-mixed-paper-2');
// hover answer preview
const hit = p.locator('article .hm-answer-hit').first(); await hit.scrollIntoViewIfNeeded(); await hit.hover(); await shot(p, 'E24-answer-preview-hover');
await hit.click(); await p.waitForTimeout(500); await shot(p, 'E25-answer-picker-anchored-from-paper');
await p.keyboard.press('Escape');
// back to common
await p.getByRole('button', { name: 'Egy közös hely' }).first().click().catch(()=>console.log('no common')); await p.waitForTimeout(500);
// choice editor details
await p.locator('article [data-answer-trigger]').first().click(); await p.waitForTimeout(400);
await panel().locator('[data-answer-kind="choice"]').click(); await p.waitForTimeout(600);
await scrollShots(p, '[role=dialog]:has([data-answer-kind])', 'E26-choice-editor', 3); await shot(p, 'E26-choice-editor');
await panel().locator('[data-answer-kind="table"]').click(); await p.waitForTimeout(600);
await panel().evaluate(e => e.scrollTop = e.scrollHeight); await shot(p, 'E27-table-editor-bottom');
await panel().locator('[data-answer-kind="box_plot_template"]').click(); await p.waitForTimeout(600);
await panel().evaluate(e => e.scrollTop = e.scrollHeight); await shot(p, 'E28-boxplot-editor-bottom');
await panel().locator('[data-answer-kind="value_table"]').click(); await p.waitForTimeout(600);
await panel().evaluate(e => e.scrollTop = e.scrollHeight); await shot(p, 'E29-value-table-editor-bottom');
await panel().locator('[data-answer-kind="figure"]').click(); await p.waitForTimeout(600);
await panel().evaluate(e => e.scrollTop = e.scrollHeight); await shot(p, 'E30-figure-answer-editor-bottom');
const edit = panel().getByRole('button', { name: 'Üres ábra szerkesztése' });
if (await edit.count()) { await edit.click(); await p.waitForTimeout(1500); await shot(p, 'E31-figure-answer-studio'); await p.getByRole('button',{name:'Mégse'}).click(); await p.waitForTimeout(500); }
const sol = panel().getByRole('button', { name: /megold/i });
console.log('sol buttons', await sol.allInnerTexts().catch(()=>[]));
if (await panel().count()) { await panel().evaluate(e => e.scrollTop = e.scrollHeight); await shot(p, 'E32-figure-answer-after-studio'); }
await p.keyboard.press('Escape'); await p.waitForTimeout(300);
// sheet default
await p.locator('main').getByRole('button', { name: /Válaszhely alapból/ }).first().scrollIntoViewIfNeeded();
await p.locator('main').getByRole('button', { name: /Válaszhely alapból/ }).first().click(); await p.waitForTimeout(500);
await shot(p, 'E33-sheet-default-answer-picker');
await b.close();
// split view picker
const s = await open(); await basicProblem(s.p, { full: false });
await s.p.locator('article [data-answer-trigger]').first().click(); await s.p.waitForTimeout(600);
await s.p.locator('[role=dialog]:has([data-answer-kind]) [data-answer-kind="choice"]').click(); await s.p.waitForTimeout(600);
await shot(s.p, 'E34-answer-picker-split-view');
await s.b.close();
})();
