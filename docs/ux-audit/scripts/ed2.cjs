const { open, shot, basicProblem } = require('./lib.cjs');
(async()=>{
const { b, p } = await open();
await basicProblem(p);
await shot(p, 'B14-problem-with-points');
// header points focus
const pts = p.locator('article input').first(); await pts.click(); await shot(p, 'B15-points-field-focused', { s: { clip: { x: 560, y: 150, width: 800, height: 300 } } });
await p.keyboard.press('Escape');
// Add figure
await p.getByRole('button',{name:'+ Ábra'}).first().click(); await p.waitForTimeout(900);
await shot(p, 'D01-add-figure-from-problem-gallery');
await p.locator('[role=dialog]').getByRole('button',{name:'Parabola', exact:true}).first().click(); await p.waitForTimeout(1500);
await shot(p, 'D02-studio-parabola-from-problem');
await p.getByRole('button',{name:'Ábra beillesztése'}).click(); await p.waitForTimeout(1500);
await shot(p, 'D03-figure-on-paper');
const fig = p.locator('article img, article svg, article figure').first();
const figs = p.locator('article [data-figure-id], article figure');
console.log('figs', await figs.count());
await figs.first().click(); await p.waitForTimeout(700);
await shot(p, 'D04-figure-selected-toolbar');

const tb = (n) => p.locator('article').getByRole('button', { name: n, exact: true }).first();
await tb('Kicsi').click(); await shot(p, 'D05-figure-size-small');
await tb('Balra').click(); await shot(p, 'D06-figure-align-left');
await tb('Ábra jobbra, szöveg mellette').click(); await p.waitForTimeout(800); await shot(p, 'D07-figure-wrap-right');
await tb('Ábrafelirat').click(); await p.waitForTimeout(500); await p.keyboard.type('1. ábra'); await shot(p, 'D08-figure-caption');
// resize handle drag
const box = await p.locator('article [data-figure-id], article figure').first().boundingBox();
if (box) { await p.mouse.move(box.x + box.width - 3, box.y + box.height - 3); await p.mouse.down(); await p.mouse.move(box.x + box.width + 60, box.y + box.height + 60, { steps: 8 }); await shot(p, 'D09-figure-resize-dragging', {wait:200}); await p.mouse.up(); }
await tb('Nagy').click(); await p.waitForTimeout(600); await shot(p, 'D10-figure-large-wrap-too-wide');
await tb('Ábra szerkesztése').click(); await p.waitForTimeout(1500); await shot(p, 'D11-studio-edit-existing-figure');
await p.getByRole('button',{name:'Mégse'}).click(); await p.waitForTimeout(600);
await tb('Kép törlése').click(); await p.waitForTimeout(500); await shot(p, 'D12-figure-delete-click');
await p.keyboard.press('Control+z'); await p.waitForTimeout(400);
await p.getByRole('button',{name:'Kész', exact:true}).click(); await p.waitForTimeout(800);
await shot(p, 'D13-figure-static-after-done');
// image upload
const [fc] = await Promise.all([p.waitForEvent('filechooser', { timeout: 5000 }).catch(()=>null), p.getByRole('button',{name:'+ Kép'}).first().click()]);
if (fc) { await fc.setFiles('/home/user/hahn-matek/docs/screenshots/b4/bank-tree.png'); await p.waitForTimeout(2000); await shot(p, 'D14-image-uploaded'); } else console.log('no filechooser');
// variant menu
await p.getByRole('button',{name:'Másik változat'}).first().click(); await p.waitForTimeout(500); await shot(p, 'B16-variant-menu');
await p.keyboard.press('Escape');
await p.locator('article').getByRole('button',{name:'Törlés', exact:true}).last().click(); await p.waitForTimeout(500); await shot(p, 'B17-delete-confirm');
await b.close();
})();
