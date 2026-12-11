const { open, shot, scrollShots, basicProblem } = require('./lib.cjs');
(async()=>{
const { b, p } = await open();
await basicProblem(p);
const trig = () => p.locator('article [data-answer-trigger]').first();
const panel = () => p.locator('[role=dialog][aria-label]').filter({ has: p.locator('[data-answer-kind]') }).first();
await trig().click(); await p.waitForTimeout(600);
await shot(p, 'E01-answer-picker-open');
const kinds = ['none','lines','grid','blank','coordinate','value_table','short_answer','figure','table','box_plot_template','choice','true_false'];
let n = 2;
for (const k of kinds) {
  if (!(await panel().count())) { await trig().click(); await p.waitForTimeout(500); }
  const t = panel().locator(`[data-answer-kind="${k}"]`);
  if (!(await t.count())) { console.log('no kind', k); continue; }
  await t.click(); await p.waitForTimeout(900);
  const nm = `E${String(n).padStart(2,'0')}-answer-kind-${k}`;
  if (await p.locator('[role=dialog]').filter({ hasText: 'Ábra készítése' }).count()) { await shot(p, nm + '-studio-opened'); await p.keyboard.press('Escape'); await p.waitForTimeout(400); }
  await shot(p, nm + '-picker');
  if (await panel().count()) await scrollShots(p, '[role=dialog]:has([data-answer-kind])', nm + '-picker', 3);
  await p.keyboard.press('Escape'); await p.waitForTimeout(400);
  if (await panel().count()) { await p.mouse.click(200, 600); await p.waitForTimeout(300); }
  await trig().scrollIntoViewIfNeeded();
  await p.locator('article').first().evaluate(a => a.scrollIntoView({ block: 'start' }));
  await shot(p, nm + '-paper');
  n++;
}
await b.close();
})();
