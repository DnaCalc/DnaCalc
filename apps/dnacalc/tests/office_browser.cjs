// Native-only: runs dnacalc serve and drives the real page in Chromium with the authored add-in.
// node apps/dnacalc/tests/office_browser.cjs target/debug/dnacalc target/dnacalc-bundle
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const {setTimeout: delay} = require('node:timers/promises');
const {join, resolve} = require('node:path');

const elementKey = 'element-6066-11e4-a52e-4f735466cecf';
const redact = text => String(text).replace(/\/[0-9a-f]{64}(?=\/)/g, '/[session]');

function start(command, args, pattern) {
  const child = spawn(command, args, {stdio: ['ignore', 'pipe', 'ignore']});
  const ready = new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`${command} did not start`)), 15000);
    let buffer = '';
    child.stdout.setEncoding('utf8').on('data', data => {
      buffer += data;
      const match = pattern.exec(buffer);
      if (match) {
        clearTimeout(timer);
        resolve(match[1]);
      }
    });
    child.once('error', error => { clearTimeout(timer); reject(error); });
    child.once('exit', code => { clearTimeout(timer); reject(new Error(`${command} exited (${code})`)); });
  });
  return {child, ready};
}

async function until(description, probe) {
  for (let attempt = 0; attempt < 160; attempt++) {
    const value = await probe();
    if (value) return value;
    await delay(150);
  }
  throw new Error(`Timed out waiting for ${description}`);
}

async function main() {
  const [binary, assets] = process.argv.slice(2);
  if (!binary || !assets) throw new Error('Supply the dnacalc binary and page bundle directory');
  const serve = start(resolve(binary), [
    'serve', '--assets', resolve(assets), '--macro-level', 'guarded', '--addin',
    join(__dirname, 'fixtures', 'office-addin', 'manifest.xml'),
  ], /Open (http:\/\/127\.0\.0\.1:[0-9]+\/[a-f0-9]{64}\/) in your browser/);
  const driver = start(process.env.CHROMEDRIVER || 'chromedriver', ['--port=0'], /started successfully on port (\d+)/i);
  let api, session, inspect;
  try {
    const [page, port] = await Promise.all([serve.ready, driver.ready]);
    api = async (method, path, body) => {
      const response = await fetch(`http://127.0.0.1:${port}${path}`, {
        method, headers: {'Content-Type': 'application/json'},
        body: body === undefined ? undefined : JSON.stringify(body),
      });
      const {value} = await response.json();
      if (value?.error === 'no such element') return null;
      if (!response.ok) throw new Error(redact(value?.message || response.status));
      return value;
    };
    const chrome = {args: ['--headless=new', '--no-sandbox', '--window-size=1280,900']};
    if (process.env.CHROME_BIN) chrome.binary = process.env.CHROME_BIN;
    session = (await api('POST', '/session', {
      capabilities: {alwaysMatch: {browserName: 'chrome', 'goog:chromeOptions': chrome}},
    })).sessionId;
    const send = (path, body) => api('POST', `/session/${session}${path}`, body);
    const execute = (script, ...args) => send('/execute/sync', {script, args});
    inspect = () => execute(`return {
      state: document.getElementById('dnacalc')?.outerHTML.slice(0, 500),
      faults: window.__dnacalcFaults,
      loading: document.getElementById('dnacalc-loading')?.textContent,
      grids: Array.from(document.querySelectorAll('[data-dnacalc="grid"]'), g => g.dataset.gridActive)
    }`);
    const find = selector => until(selector, () => send('/element', {using: 'css selector', value: selector}));
    const click = async selector => send(`/element/${(await find(selector))[elementKey]}/click`, {});
    const keys = async (selector, text) => {
      const element = await find(selector);
      await send(`/element/${element[elementKey]}/value`, {text});
    };
    const enter = async (address, value) => {
      const name = '[data-dnacalc="name-box"]';
      const formula = '[data-onecalc="formula"]';
      await click(name);
      await keys(name, `\uE009a\uE000${address}\uE007`);
      await until(`selection ${address}`, () => execute('return document.querySelector(arguments[0]).value === arguments[1]', name, address));
      await click(formula);
      await keys(formula, `\uE009a\uE000${value}\uE007`);
    };
    const valueIs = (address, expected) => until(`${address} = ${expected}`, () => execute(`
      return Object.values(window.__dnacalcRenderPlans || {}).some(read => {
        const state = JSON.parse(read());
        return state.active && state.plan?.cells.some(cell =>
          cell.address === arguments[0] && cell.shown.text === arguments[1]);
      });`, address, expected));
    await send('/url', {url: page});
    await find('[data-dnacalc="grid"][data-grid-active="true"]');
    await enter('A1', '=Probe.DOUBLE(21)');
    await valueIs('A1', '42');
    await click('[data-dnacalc="addin-toggle"]');
    await click('[data-dnacalc="addin-open-pane"]:not([hidden])');
    const pane = await find('.dc-office-pane iframe');
    assert.equal(await execute('return arguments[0].getAttribute("sandbox")', pane), 'allow-scripts allow-forms');
    const inPane = () => send('/frame', {id: pane});
    await inPane();
    await find('body[data-ready="true"]');
    assert.deepEqual(await execute(`
      let canReadPage = false;
      try { canReadPage = Boolean(window.parent.document); } catch (_) {}
      return {canReadPage, origin: window.origin, referrer: document.referrer};
    `), {canReadPage: false, origin: 'null', referrer: ''});
    await click('#fill');
    await send('/frame', {id: null});
    await valueIs('B1', '17');
    await enter('C1', '23');
    await valueIs('C1', '23');
    await inPane();
    await until('worksheet Change in the task pane', () => execute(
      'return document.getElementById("changed").textContent === "$C$1"'));
    await send('/frame', {id: null});
    await click('[data-dnacalc="addin-ribbon-command"]');
    await valueIs('D1', '31');
    await inPane();
    await click('#dialog');
    await send('/frame', {id: null});
    const dialog = await find('.dc-office-dialog[open] iframe');
    await send('/frame', {id: dialog});
    await click('#answer:not([disabled])');
    await send('/frame', {id: null});
    await inPane();
    await until('dialog reply in the task pane', () => execute(
      'return document.getElementById("dialog-answer").textContent === "Hello DNA Calc"'));
    await send('/frame', {id: null});
    assert.deepEqual(await execute('return window.__dnacalcFaults || []'), []);
    console.log('Office.js browser smoke passed: A1=42, pane B1=17, worksheet C1 event, ribbon D1=31, dialog round trip');
  } catch (error) {
    if (inspect) error.message += '\n' + JSON.stringify(await inspect().catch(() => null));
    throw error;
  } finally {
    if (api && session) await api('DELETE', `/session/${session}`).catch(() => {});
    serve.child.kill();
    driver.child.kill();
  }
}

main().catch(error => { console.error(redact(error.stack)); process.exitCode = 1; });
