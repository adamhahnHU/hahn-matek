const { open, shot } = require('./lib.cjs');
const step = async (name, fn) => { try { await fn(); } catch (e) { console.log('FAIL', name, e.message.split('\n')[0]); } };
(async()=>{
const { b, p } = await open();
const esc = async () => { await p.keyboard.press('Escape'); await p.waitForTimeout(400); };
await step('er', async () => { await p.locator('main').getByText('Érettségi', { exact: true }).first().click(); await p.waitForTimeout(900); await shot(p, 'A06-bank-erettsegi-tab'); await p.getByRole('button', { name: 'Minden feladat' }).first().click(); });
await step('imp', async () => { await p.getByRole('button', { name: 'Importálás', exact: true }).first().click(); await p.waitForTimeout(900); await shot(p, 'F09-import-dialog'); await esc(); });
await step('dup', async () => { await p.getByRole('button', { name: 'Duplikátumok', exact: true }).first().click(); await p.waitForTimeout(1500); await shot(p, 'F10-duplicates'); await esc(); });
await step('tg', async () => { await p.getByRole('button', { name: 'Telegram kapcsolat', exact: true }).first().click(); await p.waitForTimeout(900); await shot(p, 'F11-telegram-from-topbar'); await esc(); });
await b.close();
})();
