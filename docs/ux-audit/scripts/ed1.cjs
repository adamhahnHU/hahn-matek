const { open, shot } = require('./lib.cjs');
(async()=>{
const { b, p } = await open();
await shot(p, 'A01-main-split-empty');
await p.getByRole('button',{name:'+ Üres feladat hozzáadása'}).first().click(); await p.waitForTimeout(800);
await shot(p, 'B01-new-problem-editing-split');
// full editor
const full = p.locator('main').getByRole('button',{name:'Teljes'}).nth(1);
await full.click(); await p.waitForTimeout(800);
await shot(p, 'B02-new-problem-editing-full');
await p.getByText('Üres feladat — kattints ide').click(); await p.waitForTimeout(800);
await shot(p, 'B02b-new-problem-editing-full-active');
const ed = p.locator('.ProseMirror').first();
await ed.click(); await p.keyboard.type('Oldd meg a valós számok halmazán az alábbi egyenletet! ');
await p.getByRole('button',{name:'Képlet', exact:true}).click(); await p.waitForTimeout(600);
await shot(p, 'B03-formula-inserted-empty');
await p.keyboard.type('x^2-5x+6=0', {delay: 40}); await p.waitForTimeout(600);
await shot(p, 'B04-formula-typed');
const tabs = await p.locator('[role=toolbar] [role=tab]').allInnerTexts();
console.log('tabs', tabs);
let i=0; for (const t of tabs) { await p.locator('[role=toolbar] [role=tab]').nth(i).click(); await p.waitForTimeout(400); await shot(p, `B05-ribbon-tab-${i}-${t.replace(/[^a-zA-Z0-9áéíóöőúüűÁÉÍÓÖŐÚÜŰ]+/g,'_')}`, {s:{clip:{x:960,y:80,width:960,height:400}}}); i++; }
await p.locator('[role=toolbar] [role=tab]').nth(0).click();
await shot(p, 'B06-formula-editing-full');

// leave formula
await p.keyboard.press('Escape'); await p.waitForTimeout(300);
await ed.click({ position: { x: 5, y: 5 } }); await p.keyboard.press('End'); await p.waitForTimeout(300);
await shot(p, 'B07-text-mode-after-formula');
await p.getByRole('button',{name:'Jelek', exact:true}).click(); await p.waitForTimeout(400);
await shot(p, 'B08-jelek-tools-open-no-formula');
await p.getByRole('button',{name:'Jelek', exact:true}).click();
await p.keyboard.press('Enter');
await p.getByRole('button',{name:'a), b) lista'}).click(); await p.waitForTimeout(300);
await p.keyboard.type('Hány megoldása van az egyenletnek?'); await p.keyboard.press('Enter');
await p.keyboard.type('Add meg a megoldások összegét! '); await p.keyboard.press('Enter');
await p.keyboard.type('Ábrázold a függvényt!'); await p.waitForTimeout(400);
await shot(p, 'B09-subparts-list');
await p.keyboard.press('Enter'); await p.keyboard.press('Enter');
await p.getByRole('button',{name:'Kiemelt képlet'}).click(); await p.waitForTimeout(500);
await p.keyboard.type('f(x)=x^2-5x+6', {delay: 30}); await p.waitForTimeout(500);
await shot(p, 'B10-display-formula');
await p.keyboard.press('Escape'); await p.waitForTimeout(300);
await p.keyboard.press('ArrowRight'); await p.keyboard.press('Enter');
await p.getByRole('button',{name:'Táblázat', exact:true}).click(); await p.waitForTimeout(500);
await shot(p, 'B11-table-picker-popover');
const pop = p.locator('[role=dialog], [role=grid], [data-table-picker]').last();
const cells = p.locator('[role=gridcell], button[aria-label*="×"], button[data-r]');
console.log('table cells', await cells.count());
if (await cells.count() > 10) { await cells.nth(Math.min(12, (await cells.count())-1)).hover(); await shot(p, 'B11b-table-picker-hover'); await cells.nth(Math.min(12, (await cells.count())-1)).click(); }
await p.waitForTimeout(600);
await p.keyboard.type('x'); await p.keyboard.press('Tab'); await p.keyboard.type('1'); await p.keyboard.press('Tab'); await p.keyboard.type('2');
await shot(p, 'B12-table-inserted-table-bar');
require('fs').writeFileSync('ed.html', await p.locator('body').innerHTML());
await p.getByRole('button',{name:'Kész', exact:true}).click(); await p.waitForTimeout(800);
await shot(p, 'B13-problem-done-static');
await b.close();
})();
