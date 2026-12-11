const { open, shot, basicProblem } = require('./lib.cjs');
(async()=>{
const s = await open(); await basicProblem(s.p, { full: false });
await shot(s.p, 'B18-problem-split-view');
await s.p.locator('[data-item-id] [data-answer-trigger]').first().click(); await s.p.waitForTimeout(600);
await s.p.locator('[role=dialog]:has([data-answer-kind]) [data-answer-kind="choice"]').click(); await s.p.waitForTimeout(600);
await shot(s.p, 'E34-answer-picker-split-view');
await s.p.keyboard.press('Escape');
await s.p.locator('[data-item-id]').getByText('Adott az').first().click(); await s.p.waitForTimeout(700);
await shot(s.p, 'B19-editing-split-view-ribbon');
await s.p.getByRole('button',{name:'Jelek', exact:true}).click(); await s.p.waitForTimeout(400);
await shot(s.p, 'B20-editing-split-view-jelek');
await s.b.close();
})();
