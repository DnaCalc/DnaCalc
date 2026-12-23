// Presses every button and every menu entry of Classic's ribbon, as a person would, and says which ones stop the
// page, report a fault or cannot be reached. Places without a command yet are listed, not counted as faults.
//
//   node docs/guide/ui-explorer/press-everything.mjs <address of a page bundle> [tab id ...]
//
// The tabs run side by side, three at a time; Home and Formulas hold most places and take a few minutes. A second
// try in a new window tells a slow page from a place that is out of reach.
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const WORKBOOK = join(resolve(dirname(fileURLToPath(import.meta.url)), '../../..'), 'docs/guide/skinning/examples/Loan.xlsx');
const [address, ...wanted] = process.argv.slice(2);
if (!address) throw new Error('usage: press-everything.mjs <address of a page bundle> [tab id ...]');

const browser = await chromium.launch();

/** A window with a workbook and the tab open. `faults` receives what the page reports. */
async function open(tab, faults) {
  const page = await browser.newPage({ viewport: { width: 1900, height: 900 } });
  page.setDefaultTimeout(4000);
  page.on('pageerror', (error) => faults.push(`the page stopped: ${error.message.slice(0, 300)}`));
  page.on('console', (message) => { if (message.type() === 'error') faults.push(message.text().slice(0, 300)); });
  await page.goto(address);
  await page.waitForSelector('[data-cell=A1]', { timeout: 60000 });
  await page.setInputFiles('input[type=file]', WORKBOOK);
  await page.waitForFunction(() => document.querySelector('[data-cell=A1]')?.textContent.includes('Principal'));
  await page.click('[data-cell=B4]');
  if (tab) await page.click(`[data-ribbon-tab='${tab}']`);
  await page.waitForTimeout(300);
  return page;
}

/** The places on the screen under `root`. */
const places = (page, root) => page.evaluate((root) =>
  [...document.querySelectorAll(root)].flatMap((part) => [...part.querySelectorAll('[data-node], [data-node-open]')])
    .filter((element) => element.getBoundingClientRect().width > 3 && !element.matches('.dna-bar-separator, option'))
    .map((element) => ({
      id: element.dataset.node ?? element.dataset.nodeOpen,
      menu: Boolean(element.dataset.nodeOpen || (element.getAttribute('aria-haspopup') && !element.dataset.command)),
      box: element.matches('input, select'),
      off: element.disabled || element.getAttribute('aria-disabled') === 'true',
      unbuilt: Boolean(element.closest('[data-unbuilt=true]')),
      label: (element.getAttribute('aria-label') || element.innerText || element.title || '').replace(/\s+/g, ' ').trim().slice(0, 50),
    })), root);

async function press(page, { id, menu }) {
  const arrow = page.locator(`[data-node-open='${id}']`);
  await (menu && await arrow.count() ? arrow : page.locator(`[data-node='${id}']`)).first().click();
}

async function walk(tab) {
  const faults = [], count = { pressed: 0, menus: 0, off: 0 }, bad = [], unbuilt = [];
  let page = await open(tab, faults);
  const renew = async () => { await page.close(); page = await open(tab, faults); };
  const queue = (await places(page, '[role=tabpanel]')).map((place) => ({ path: [], place }));
  const seen = new Set();
  for (let next = queue.shift(); next; next = queue.shift()) {
    const { path, place, again } = next;
    const key = `${place.id}${place.menu ? ' >' : ''}`;
    if (seen.has(key) && !again) continue;
    seen.add(key);
    const name = [...path, place].map((step) => step.label || step.id).join(' > ');
    if (place.unbuilt) { unbuilt.push(name); continue; }
    if (place.off || place.box) { count.off++; continue; }
    faults.length = 0;
    try {
      for (const step of path) await press(page, step);
      if (place.menu) {
        const before = new Set((await places(page, 'body')).map((entry) => `${entry.id}${entry.menu}`));
        await press(page, place);
        await page.waitForTimeout(150);
        for (const entry of await places(page, 'body')) {
          if (!before.has(`${entry.id}${entry.menu}`)) queue.push({ path: [...path, place], place: entry });
        }
        count.menus++;
      } else {
        await press(page, place);
        await page.waitForTimeout(350);
        count.pressed++;
      }
    } catch (error) {
      if (again) bad.push(`${name}: ${error.message.split('\n')[0]}`);
      else queue.push({ ...next, again: true });
      await renew();
      continue;
    }
    if (faults.length) {
      bad.push(`${name}: ${faults.join('; ')}`);
      await renew();
      continue;
    }
    try {
      for (let turn = 0; turn < 4; turn++) await page.keyboard.press('Escape');
      if (!await page.locator(`[data-ribbon-tab='${tab}'][aria-selected=true]`).count()) await page.click(`[data-ribbon-tab='${tab}']`);
      await page.click('[data-cell=B4]');
    } catch {
      // A hidden row or another page of the window: the next place starts anew.
      await renew();
    }
  }
  await page.close();
  console.log(`${tab}: ${count.pressed} pressed, ${count.menus} menus, ${count.off} off or boxes, ${unbuilt.length} without a command, ${bad.length} faults`);
  for (const line of bad) console.log(`  FAULT ${line}`);
  for (const line of unbuilt) console.log(`  no command: ${line}`);
  return bad.length;
}

const first = await open(null, []);
// File opens a page of its own, not a tab.
const tabs = wanted.length ? wanted : await first.evaluate(() =>
  [...document.querySelectorAll('[role=tab][data-ribbon-tab]')].map((tab) => tab.dataset.ribbonTab));
await first.close();
let faults = 0;
await Promise.all([0, 1, 2].map(async () => {
  while (tabs.length) faults += await walk(tabs.shift());
}));
await browser.close();
process.exitCode = faults ? 1 : 0;
