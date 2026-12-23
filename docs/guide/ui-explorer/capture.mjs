// Builds the UI explorer from the running application.
//
//   node docs/guide/ui-explorer/capture.mjs <address of a page bundle> [output folder]
//
// It drives the application as a person would, takes a picture of each scene, asks the live page where every
// named part and every command place is, and records the messages that a command really sends to the host.
// Names and purposes come from parts.json, commands from ../skinning/catalogue.json, and what a message means
// from the doc comments of the contract. Playwright must be resolvable (NODE_PATH).
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '../../..');
const [address, folder = join(root, 'target/ui-explorer')] = process.argv.slice(2);
if (!address) throw new Error('usage: capture.mjs <address of a page bundle> [output folder]');
const read = (path) => readFileSync(join(root, path), 'utf8');
const lines = new Map();
const linesOf = (path) => lines.get(path) ?? lines.set(path, read(path).split('\n')).get(path);
mkdirSync(join(folder, 'img'), { recursive: true });

const parts = JSON.parse(readFileSync(join(here, 'parts.json'), 'utf8'));
const catalogue = JSON.parse(read('docs/guide/skinning/catalogue.json'));
const WORKBOOK = join(root, 'docs/guide/skinning/examples/Loan.xlsx');

// ---- What the sources say -------------------------------------------------------------------------------

/** `path#text` as `path:line`. A text that is no longer there stops the build, so a link cannot go stale. */
function place(source) {
  const [path, text] = source.split('#');
  if (!text) return linesOf(path) && path;
  const at = linesOf(path).findIndex((line) => line.includes(text));
  if (at < 0) throw new Error(`parts.json: ${path} no longer holds "${text}"`);
  return `${path}:${at + 1}`;
}

/** The variants of a contract enum, each with its doc comment and its line. */
function variants(path, name) {
  const all = linesOf(path), found = {};
  let doc = [];
  for (let at = all.findIndex((line) => line.startsWith(`pub enum ${name} {`)) + 1; all[at] !== '}'; at++) {
    const comment = all[at].match(/^    \/\/\/ ?(.*)/), variant = all[at].match(/^    ([A-Z]\w*)/);
    if (comment) doc.push(comment[1]);
    if (variant) {
      found[variant[1]] = { does: doc.join(' ').replace(/ ?New in 1\.\d+\./, '').replace(/\[?`([^`]*)`\]?/g, '$1'), at: `${path}:${at + 1}` };
      doc = [];
    }
  }
  return found;
}

const contract = {
  request: variants('crates/calc-skin/src/wire.rs', 'WorkbookRequest'),
  change: variants('crates/calc-skin/src/workbook.rs', 'ModelChange'),
  operation: variants('crates/calc-skin/src/workbook.rs', 'Operation'),
  query: variants('crates/calc-skin/src/workbook.rs', 'WorkbookQuery'),
};

/** Where a command is registered: the line that names its id, best where its label stands beside it. */
function registrations() {
  const files = execSync("git ls-files 'apps/*/src/*.rs' 'apps/*/src/**/*.rs'", { cwd: root, encoding: 'utf8' }).trim().split('\n')
    .filter((path) => !/dna-calc-desktop|onecalc/.test(path));
  const labels = new Map(catalogue.commands.map((command) => [command.id, command.label]));
  const best = new Map();
  for (const path of files) {
    const all = linesOf(path);
    all.forEach((line, at) => {
      for (const [, id] of line.matchAll(/"([a-z][a-z0-9-]*(?:\.[a-z0-9-]+)+)"/g)) {
        if (!labels.has(id)) continue;
        const near = all.slice(at, at + 3).join(' ');
        const score = (near.includes(`"${labels.get(id)}"`) ? 4 : 0) + (/ViewCommand|command\(|toggle\(|paste\(|spec\(/.test(all.slice(Math.max(0, at - 1), at + 1).join(' ')) ? 2 : 0)
         
          + (/pub const|^const/.test(line) ? 1 : 0) - (/CommandNode|#\[test\]|assert|QatPlacement|session\.command|data-command/.test(near) ? 6 : 0);
        if (score > (best.get(id)?.score ?? 0)) best.set(id, { score, at: `${path}:${at + 1}` });
      }
    });
  }
  return best;
}

/** Every place of a view file's tree, by id, with the names above it. */
function places(file) {
  const found = {}, chrome = JSON.parse(read(file)).chrome;
  const walk = (nodes, path) => {
    let group = [];
    for (const node of nodes ?? []) {
      if (node.kind === 'separator' && path.length === 1 && node.label) { group = [node.label]; continue; }
      const { children, ...own } = node;
      found[node.id] = { path: [...path, ...group], node: children ? { ...own, children: children.length } : own };
      walk(children, [...path, ...group, node.label]);
    }
  };
  for (const tab of chrome.ribbon?.tabs ?? []) {
    if (tab.command) found[tab.id] = { path: [], node: { id: tab.id, kind: 'tab', label: tab.label, keytip: tab.keytip, command: tab.command } };
    walk(tab.items, [tab.label]);
  }
  walk(chrome.menus, []);
  for (const bar of chrome.toolbars ?? []) walk(bar.items, [`${bar.label ?? bar.id} toolbar`]);
  return found;
}
const STARTERS = 'docs/guide/skinning/examples/starters/';
const ribbon = places(`${STARTERS}excel-ribbon.dnaview.json`);
const retro = places(`${STARTERS}retro.dnaview.json`);

// ---- What the running page says -------------------------------------------------------------------------

const RECORDER = () => {
  window.__wire = [];
  const seen = new WeakSet(), send = Worker.prototype.postMessage;
  const text = (data) => (typeof data === 'string' ? data : [].concat(data?.packet ?? data ?? []).find((part) => typeof part === 'string'));
  const keep = (from, data) => {
    try {
      const packet = JSON.parse(text(data));
      if (packet?.message) window.__wire.push({ from, request: packet.request, message: packet.message });
    } catch { /* not one of ours */ }
  };
  Worker.prototype.postMessage = function (data, ...rest) {
    if (!seen.has(this)) {
      seen.add(this);
      this.addEventListener('message', (event) => keep('host', event.data));
    }
    keep('page', data);
    return send.call(this, data, ...rest);
  };
};

/** Asks the page where each part and each place is. What something else covers is left out. */
const SURVEY = (parts) => {
  const seen = (element) => {
    const box = element.getBoundingClientRect();
    const left = Math.max(0, box.left), top = Math.max(0, box.top);
    const right = Math.min(innerWidth, box.right), bottom = Math.min(innerHeight, box.bottom);
    if (right - left < 4 || bottom - top < 4) return null;
    const points = [[.5, .5], [.1, .5], [.9, .5], [.5, .1], [.5, .9], [.02, .02], [.98, .98]];
    const hit = points.some(([x, y]) => {
      const at = document.elementFromPoint(left + (right - left) * x, top + (bottom - top) * y);
      return at && (element.contains(at) || at.contains(element) && getComputedStyle(element).pointerEvents === 'none');
    });
    return hit ? [left, top, right - left, bottom - top].map(Math.round) : null;
  };
  // Which parts hold an element, the nearest first.
  const known = new Map();
  for (const part of parts) for (const element of document.querySelectorAll(part.select)) known.set(element, [...(known.get(element) ?? []), part.id]);
  const holders = (element) => {
    const path = [];
    for (let at = element.parentElement; at; at = at.parentElement) path.push(...(known.get(at) ?? []));
    return path;
  };
  const found = [];
  for (const part of parts) {
    for (const element of document.querySelectorAll(part.select)) {
      const box = seen(element);
      if (box) found.push({ part: part.id, label: part.label ? element.getAttribute(part.label) : undefined, in: holders(element), box });
    }
  }
  const words = (element) => {
    const copy = element.cloneNode(true);
    copy.querySelectorAll('kbd, small, .dna-bar-key').forEach((key) => key.remove());
    return (copy.innerText || copy.textContent || '').replace(/[▾▸]/g, '').replace(/\s+/g, ' ').trim();
  };
  for (const element of document.querySelectorAll('[data-command], [data-node], [data-node-open], [data-ribbon-tab]')) {
    const box = seen(element);
    if (!box || element.matches('.dna-bar-separator, option')) continue;
    const node = element.dataset.node ?? element.dataset.nodeOpen ?? element.dataset.ribbonTab;
    found.push({
      node, command: element.dataset.command, opens: element.dataset.nodeOpen ? true : undefined,
      kind: element.closest('.dna-bar-entry')?.dataset.kind ?? (element.dataset.ribbonTab ? 'tab' : 'button'),
      bar: element.closest('[data-bar]')?.dataset.bar,
      label: (element.getAttribute('aria-label') || words(element) || element.title || element.dataset.command || node).slice(0, 80),
      off: element.disabled || element.getAttribute('aria-disabled') === 'true' || undefined,
      unbuilt: element.closest('[data-unbuilt=true]') ? true : undefined,
      in: [...(known.get(element) ?? []), ...holders(element)],
      box,
    });
  }
  return found;
};

const browser = await chromium.launch();
async function window_() {
  const page = await browser.newPage({ viewport: { width: 1280, height: 760 }, deviceScaleFactor: 1.5 });
  page.setDefaultTimeout(6000);
  page.on('pageerror', (error) => { throw new Error(`the page stopped: ${error.message}`); });
  await page.addInitScript(RECORDER);
  await page.goto(address);
  await page.waitForSelector('[data-cell=A1]', { timeout: 60000 });
  await page.setInputFiles('input[type=file]', WORKBOOK);
  await page.waitForFunction(() => document.querySelector('[data-cell=A1]')?.textContent.includes('Principal'));
  await quiet(page);
  return page;
}

/** Waits until nothing has gone either way for a moment. */
async function quiet(page, still = 200) {
  let last = -1;
  for (let turn = 0; turn < 15; turn++) {
    const now = await page.evaluate(() => window.__wire.length);
    if (now === last) return;
    last = now;
    await page.waitForTimeout(still);
  }
}
const click = (page, selector, options) => page.click(selector, options);
const cell = (page, at) => click(page, `[data-cell=${at}]`);
const escape = async (page) => { for (let turn = 0; turn < 3; turn++) await page.keyboard.press('Escape'); };
const menu = (page) => click(page, "[data-node='views']");
async function view(page, id) { await menu(page); await click(page, `[data-node='views.${id}']`); await quiet(page); }
async function tab(page, name) { await page.locator('[data-ribbon-tab]', { hasText: new RegExp(`^${name}$`) }).click(); await quiet(page); }
async function starter(page, id) {
  await menu(page);
  await click(page, "[data-node='views.new']");
  await click(page, `[data-starter='${id}']`);
  await click(page, "[data-command='studio.try-on']");
  await click(page, "[data-command='arrange.keep-suggestion-for-me']");
  await quiet(page);
}

// Each entry of `lanes` has its own window, so the lanes run side by side.
const lanes = [
  [
    { id: 'classic', name: 'Classic, Home tab', group: 'Classic', view: 'classic', go: (page) => cell(page, 'B4') },
    { id: 'classic-insert', name: 'Insert tab', group: 'Classic', view: 'classic', go: (page) => tab(page, 'Insert') },
    { id: 'classic-formulas', name: 'Formulas tab', group: 'Classic', view: 'classic', go: (page) => tab(page, 'Formulas') },
    { id: 'classic-data', name: 'Data tab', group: 'Classic', view: 'classic', go: (page) => tab(page, 'Data') },
    { id: 'classic-view', name: 'View tab', group: 'Classic', view: 'classic', go: (page) => tab(page, 'View') },
    { id: 'ribbon-menu', name: 'A ribbon menu, open', group: 'Menus and dialogs', view: 'classic', go: async (page) => { await tab(page, 'Home'); await click(page, "[data-node-open='h-v']"); } },
    { id: 'context-menu', name: 'Context menu', group: 'Menus and dialogs', view: 'classic', go: async (page) => { await escape(page); await page.click('[data-cell=B3]', { button: 'right' }); } },
    { id: 'dialog', name: 'Format Cells dialog', group: 'Menus and dialogs', view: 'classic', go: async (page) => { await escape(page); await cell(page, 'B4'); await page.keyboard.press('Control+1'); await page.waitForSelector('[data-dialog-ready=true]'); } },
  ],
  [
    { id: 'view-menu', name: 'View menu, open', group: 'The window', view: 'classic', go: async (page) => { await cell(page, 'B4'); await menu(page); } },
    { id: 'file-page', name: 'File page', group: 'The window', view: 'classic', go: async (page) => { await page.keyboard.press('Escape'); await click(page, '[data-ribbon-tab=f]'); } },
    { id: 'print', name: 'Print preview', group: 'The window', view: 'classic', go: async (page) => { await click(page, "[data-command='file.print']"); await page.waitForSelector('.dna-print-preview'); await page.waitForTimeout(800); } },
    { id: 'panel', name: 'A side panel', group: 'The window', view: 'classic', go: async (page) => { await click(page, "[data-command='classic.print-preview'], .dna-print-preview button"); await quiet(page); await cell(page, 'B4'); await menu(page); await click(page, "[data-command='inspector.dock']"); await quiet(page); } },
    { id: 'beside', name: 'Two views side by side', group: 'The window', view: 'classic', go: async (page) => { await menu(page); await click(page, "[data-command='inspector.dock']"); await menu(page); await click(page, "[data-node='views.beside']"); await click(page, "[data-node='views.beside.map']"); await quiet(page); } },
  ],
  [
    { id: 'inspector', name: 'Inspector', group: 'Other views', view: 'inspector', go: async (page) => { await cell(page, 'B4'); await view(page, 'inspector'); } },
    { id: 'notebook', name: 'Notebook', group: 'Other views', view: 'notebook', go: async (page) => { await view(page, 'notebook'); await click(page, "[data-command='notebook.draft']"); await quiet(page); } },
    { id: 'notebook-parts', name: 'Notebook, formula parts', group: 'Other views', view: 'notebook', go: async (page) => { await view(page, 'notebook'); await click(page, "[data-command='notebook.draft']"); await quiet(page); await click(page, "[data-command='notebook.keep']"); await quiet(page); await click(page, "[data-command='notebook.tree']"); await page.waitForSelector('.dna-live-tree table'); await quiet(page); } },
    { id: 'map', name: 'Model map', group: 'Other views', view: 'map', go: (page) => view(page, 'map') },
    { id: 'forms', name: 'Forms maker', group: 'Other views', view: 'forms', go: async (page) => { await view(page, 'app'); await click(page, '[data-dnacalc=create-app]'); await quiet(page); } },
  ],
  [
    { id: 'retro', name: 'Retro, menus and toolbars', group: 'Custom views', view: 'custom.retro', go: async (page) => { await cell(page, 'B4'); await starter(page, 'retro'); } },
    { id: 'agentic', name: 'Agentic, grid and chat', group: 'Custom views', view: 'custom.agentic', go: async (page) => { await view(page, 'classic'); await starter(page, 'agentic'); } },
  ],
];

const scenes = [];
const failures = { push(text) { console.error(text); this.all.push(text); }, all: [] };
async function shoot(lane) {
  const page = await window_();
  for (const { go, ...scene } of lane) {
    try {
      await go(page);
      await quiet(page);
      await page.waitForTimeout(250);
      scene.found = await page.evaluate(SURVEY, parts);
      const picture = await page.screenshot({ type: 'jpeg', quality: 86 });
      writeFileSync(join(folder, 'img', `${scene.id}.jpg`), picture);
      scenes.push(scene);
    } catch (error) {
      await page.screenshot({ path: join(folder, `failed-${scene.id}.png`) });
      failures.push(`${scene.id}: ${error.message.split('\n')[0]}`);
    }
  }
  await page.close();
}

// ---- What a command sends -------------------------------------------------------------------------------

const only = (object) => Object.keys(object ?? {})[0];
const name = (value) => (typeof value === 'string' ? value : only(value));
/** One message in words: what kind it is, what it carries, and where the contract declares it. */
function told({ from, message }) {
  const kind = only(message), body = message[kind];
  if (from === 'page') {
    const request = name(body), value = body?.[request];
    const uses = [];
    if (request === 'Commit' || request === 'Preview') {
      for (const change of (value.batch ?? value).changes) if (change.Model) uses.push({ group: 'change', id: name(change.Model) });
    }
    if (request === 'Run') uses.push({ group: 'operation', id: name(value) });
    if (request === 'Ask' || request === 'Watch') uses.push({ group: 'query', id: name(value.query) });
    return { from, name: request, uses, body };
  }
  return { from, name: kind === 'WorkbookReply' ? name(body) : kind, uses: [], body: undefined };
}
const NOISE = new Set(['AcknowledgeTiles', 'Tile', 'Frame', 'Accepted', 'ReportScroll', 'Unwatch', 'Unwatched']);
async function recorded(page, act) {
  await page.waitForTimeout(200);
  await quiet(page);
  await page.evaluate(() => { window.__wire.length = 0; });
  await act();
  await page.waitForTimeout(400);
  await quiet(page);
  const wire = await page.evaluate(() => window.__wire.splice(0));
  return wire.map(told).filter((message) => !NOISE.has(message.name));
}

const sent = {};
const SKIP = /^(file\.(open|close|new|save|save-as|options|print)|shell\.help|macro\.|studio\.|assistant\.)/;
async function record(lane, scene) {
  const page = await window_();
  await cell(page, 'B4');
  for (const { command } of lane) {
    try {
      // Undo and Redo need something to take back.
      if (/^edit\.(undo|redo)$/.test(command)) {
        await page.keyboard.press('Control+b');
        await quiet(page, 120);
        if (command === 'edit.redo') await page.keyboard.press('Control+z');
        await quiet(page, 120);
      }
      if (command === 'classic.paste-all') {
        await page.keyboard.press('Control+c');
        await quiet(page);
      }
      const before = await page.evaluate(() => window.__dnaProbe().view);
      const button = page.locator(`[data-command="${command}"]:visible`).first();
      const messages = await recorded(page, async () => {
        const typed = { 'grid.font-name': 'Arial', 'grid.font-size': '14', 'grid.number-format': 'Percentage' }[command];
        if (!typed) return button.click();
        await button.fill(typed);
        await button.press('Enter');
      });
      const opened = await page.evaluate(() => document.querySelector('[data-dnacalc=dialog] h2')?.textContent);
      const after = await page.evaluate(() => window.__dnaProbe().view);
      sent[command] = { messages, opened: opened ?? undefined, in: scene.name };
      if (command.startsWith('shell.toggle-')) await button.click();
      if (after !== before) throw new Error(`it changed the view to ${after}`);
      for (let turn = 0; turn < 2; turn++) await page.keyboard.press('Escape');
      if (messages.some((message) => message.name === 'Commit')) await page.keyboard.press('Control+z');
      await cell(page, 'B4');
    } catch (error) {
      await page.screenshot({ path: join(folder, `failed-${command}.png`) });
      failures.push(`recording ${command}: ${error.message.slice(0, 900)}`);
      await page.close();
      return record(lane.slice(lane.findIndex((entry) => entry.command === command) + 1), scene);
    }
  }
  await page.close();
}

const gestures = {};
async function gesture() {
  const page = await window_();
  const keep = async (id, does, act) => {
    try { gestures[id] = { does, messages: await recorded(page, act) }; } catch (error) { failures.push(`gesture ${id}: ${error.message.split('\n')[0]}`); }
  };
  await keep('cell', 'Click B3, type 25, press Enter', async () => { await cell(page, 'B3'); await page.keyboard.type('25'); await page.keyboard.press('Enter'); });
  await keep('name-box', 'Type D10 in the Name Box, press Enter', async () => { await click(page, '[data-dnacalc=name-box]'); await page.fill('[data-dnacalc=name-box]', 'D10'); await page.keyboard.press('Enter'); });
  await cell(page, 'E1');
  await keep('formula-bar', 'Type =B4*12 in the formula bar, press Enter', async () => { await click(page, '[data-dnacalc=formula-bar]'); await page.keyboard.type('=B4*12'); await page.keyboard.press('Enter'); });
  await keep('column', 'Click the heading of column C', () => click(page, "[data-sheet-column='C']"));
  await keep('zoom', 'Click Zoom In', () => click(page, '[data-dnacalc=zoom-in]'));
  await keep('new-sheet', 'Click +', () => click(page, '[data-dnacalc=new-sheet]'));
  await page.close();
}

// ---- Putting it together --------------------------------------------------------------------------------

const began = Date.now();
const clock = (what) => console.log(`${what} after ${Math.round((Date.now() - began) / 1000)} s`);
await Promise.all(lanes.map(shoot));
clock('pictures');
const home = scenes.find((scene) => scene.id === 'classic');
const buttons = home.found.filter((entry) => entry.command && !entry.off && !SKIP.test(entry.command) && entry.kind !== 'tab')
  .filter((entry, at, all) => all.findIndex((other) => other.command === entry.command) === at);
const third = Math.ceil(buttons.length / 3);
await Promise.all([gesture(), ...[0, 1, 2].map((turn) => record(buttons.slice(turn * third, (turn + 1) * third), home))]);
await browser.close();
clock(`${buttons.length} commands recorded`);
if (failures.all.length) throw new Error(`${failures.all.length} not captured, see above`);

const order = lanes.flat().map((scene) => scene.id);
scenes.sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id));
const registered = registrations();
const commands = catalogue.commands.map((command) => ({ ...command, at: registered.get(command.id)?.at }));
const used = (group) => new Set([...Object.values(sent), ...Object.values(gestures)].flatMap((entry) => entry.messages).flatMap((message) => message.uses).filter((use) => use.group === group).map((use) => use.id));
const pick = (group) => Object.fromEntries([...used(group)].filter((id) => contract[group][id]).map((id) => [id, contract[group][id]]));
const data = {
  made: new Date().toISOString().slice(0, 10),
  commit: execSync('git rev-parse --short HEAD', { cwd: root, encoding: 'utf8' }).trim(),
  contract: catalogue.contract,
  parts: parts.map(({ select, source, label, ...part }) => ({ ...part, at: place(source) })),
  scenes,
  commands,
  sent,
  gestures,
  ribbon,
  retro,
  blocks: Object.fromEntries(catalogue.blocks.map((block) => [block.id, block])),
  regions: Object.fromEntries(catalogue.regions.map((region) => [region.region, { blocks: region.blocks, example: region.minimal?.document }])),
  schemas: catalogue.schemas.map((schema) => schema.schema),
  counts: Object.fromEntries(Object.entries(contract).map(([group, all]) => [group, Object.keys(all).length])),
  contractWords: { request: contract.request, change: pick('change'), operation: pick('operation'), query: pick('query') },
  concepts: Object.fromEntries(Object.entries({
    arrangement: 'crates/calc-skin/src/declarations.rs#pub struct Arrangement', view: 'apps/dna-kit/src/view.rs#pub struct ViewSpec',
    region: 'apps/dna-skin-runtime/src/blocks.rs#pub enum Region', block: 'apps/dna-skin-runtime/src/blocks.rs#pub struct BlockSpec',
    place: 'crates/calc-skin/src/nodes.rs#pub struct CommandNode', command: 'apps/dna-skin-runtime/src/commands.rs#pub struct CommandSpec',
    message: 'crates/calc-skin/src/wire.rs#pub enum WorkbookRequest', host: 'crates/calc-host/src/session.rs#pub struct HostSession',
    serve: 'crates/calc-skin-host/src/lib.rs#WorkbookRequest::Commit(batch) =>',
  }).map(([id, source]) => [id, place(source)])),
};
writeFileSync(join(folder, 'data.json'), JSON.stringify(data));
copyFileSync(join(here, 'page.html'), join(folder, 'index.html'));
console.log(`${scenes.length} scenes, ${scenes.reduce((sum, scene) => sum + scene.found.length, 0)} places on pictures, ${Object.keys(sent).length} commands recorded, ${commands.filter((command) => !command.at).length} commands without a source line`);
console.log(`written to ${folder}`);
