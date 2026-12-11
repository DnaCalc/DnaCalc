// Native-only: runs dnacalc serve and uses a workbook's UserForm in headless Chromium as a person does (dc-3ir9d).
// CHROME=<chromium> bun apps/dnacalc/tests/userform_browser.mjs target/debug/dnacalc <page bundle> <workbook.xlsm> [shots dir]
// The workbook's Workbook_Open shows UserForm1 (apps/dnacalc/tests/fixtures/userforms/controls.xlsm: Label1, TextBox1, CheckBox1,
// OptionButton1-3, ListBox1, ComboBox1, CommandButton1 (Default), CommandButton2 (Cancel), Frame1); OK writes the
// controls' values to A1:A6 and unloads the form, and the macro then writes B1. TextBox1's BeforeUpdate keeps the focus
// while the box is empty (Cancel), its Exit writes B2, and a double click on a ListBox1 row writes B3.
// With pages.xlsm (Excel's saved form with one of every control) it turns a MultiPage page, a TabStrip tab and a
// SpinButton, whose handlers write A1:A3, and closes with CommandButton1.
import { spawn } from "node:child_process";
import { resolve, join, basename } from "node:path";
import { mkdirSync } from "node:fs";
import { browser } from "../../../docs/guide/skinning/shots/cdp.mjs";

const [binary, assets, workbook, shots] = process.argv.slice(2);
if (!binary || !assets || !workbook) throw new Error("Supply the dnacalc binary, the page bundle and the workbook");
if (shots) mkdirSync(shots, { recursive: true });

function serve() {
  const child = spawn(resolve(binary), ["serve", "--assets", resolve(assets), "--macro-level", "guarded"], { stdio: ["ignore", "pipe", "inherit"] });
  const ready = new Promise((ok, fail) => {
    let buffer = "";
    const timer = setTimeout(() => fail(new Error("dnacalc serve did not start")), 20000);
    child.stdout.setEncoding("utf8").on("data", data => {
      buffer += data;
      const match = /Open (http:\/\/127\.0\.0\.1:[0-9]+\/[a-f0-9]{64}\/) in your browser/.exec(buffer);
      if (match) { clearTimeout(timer); ok(match[1]); }
    });
    child.once("exit", code => { clearTimeout(timer); fail(new Error(`dnacalc serve exited (${code})`)); });
  });
  return { child, ready };
}

const server = serve();
const page = await browser(1280, 860);
const until = async (what, probe, tries = 200) => {
  for (let i = 0; i < tries; i++) {
    const value = await probe();
    if (value) return value;
    await page.sleep(100);
  }
  throw new Error(`Timed out waiting for ${what}`);
};
const js = (expression) => page.eval(expression);
// The centre of an element in CSS pixels, for a real mouse click.
const centre = async (selector) => JSON.parse(await until(selector, () => js(`(() => {
  const node = document.querySelector(${JSON.stringify(selector)});
  if (!node) return "";
  const box = node.getBoundingClientRect();
  return box.width ? JSON.stringify({ x: box.left + box.width / 2, y: box.top + box.height / 2 }) : "";
})()`)));
const click = async (selector) => { const { x, y } = await centre(selector); await page.click(x, y); };
const shot = async (name) => { if (shots) await page.shot(join(shots, name)); };
const cell = (address) => js(`(() => {
  for (const read of Object.values(window.__dnacalcRenderPlans || {})) {
    const state = JSON.parse(read());
    const found = state.active && state.plan?.cells.find(cell => cell.address === ${JSON.stringify(address)});
    if (found) return found.shown.text;
  }
  return null;
})()`);
const control = (name, inner = "input, select, textarea, button, legend, div") => `.dnacalc-uf-window [data-control="${name}"] ${inner}`;

try {
  const url = await server.ready;
  await page.goto(url, 3000);
  await until("the grid", () => js(`Boolean(document.querySelector('[data-dnacalc="grid"][data-grid-active="true"]'))`));
  // Open the workbook through the page's own file input, as the Open button's picker does.
  const { root } = await page.send("DOM.getDocument", { depth: -1, pierce: true });
  const { nodeId } = await page.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"][accept*=".xlsm"]' });
  if (!nodeId) throw new Error("no workbook file input in the page");
  await page.send("DOM.setFileInputFiles", { nodeId, files: [resolve(workbook)] });
  await until("the form", () => js(`Boolean(document.querySelector(".dnacalc-uf-window"))`));
  await page.sleep(400);
  if (basename(workbook) === "pages.xlsm") {
    await pages();
  } else {
    await controls();
  }
  const faults = await js(`JSON.stringify(window.__dnacalcFaults || [])`);
  if (faults !== "[]") throw new Error(`page faults ${faults}`);
  console.log("UserForm browser check passed");
} catch (error) {
  await shot("99-failure.png").catch(() => {});
  console.error(error.stack || error);
  process.exitCode = 1;
} finally {
  await page.close();
  server.child.kill();
}

async function shown(name) {
  return js(`(() => {
    const node = document.querySelector('.dnacalc-uf-window [data-control="${name}"]');
    return Boolean(node) && getComputedStyle(node).display !== "none";
  })()`);
}

async function pages() {
  for (const name of ["MultiPage1", "TabStrip1", "SpinButton1", "ScrollBar1", "TextBox4", "CheckBox3"]) {
    await until(`${name} drawn`, () => js(`Boolean(document.querySelector('.dnacalc-uf-window [data-control="${name}"]'))`));
  }
  if (!(await shown("TextBox4")) || (await shown("CheckBox3"))) throw new Error("the first page is not the one shown");
  await shot("01-pages-shown.png");
  await click(`.dnacalc-uf-window [data-control="MultiPage1"] [data-tab="1"]`);
  await until("Page2 shown", async () => (await shown("CheckBox3")) && !(await shown("TextBox4")));
  await click(`.dnacalc-uf-window [data-control="TabStrip1"] [data-tab="1"]`);
  await until("the second tab selected", () => js(`document.querySelector('.dnacalc-uf-window [data-control="TabStrip1"] [data-tab="1"]').getAttribute("aria-selected") === "true"`));
  await click(`.dnacalc-uf-window [data-control="SpinButton1"] [data-spin="up"]`);
  await page.sleep(300);
  await shot("02-pages-used.png");
  await click(control("CommandButton1", "button"));
  await until("the form closes", () => js(`!document.querySelector(".dnacalc-uf-window")`));
  await until("B1 after Show returns", async () => (await cell("B1")) === "after");
  const values = [];
  for (const address of ["A1", "A2", "A3", "B1"]) values.push(`${address}=${await cell(address)}`);
  console.log("cells:", values.join(" "));
  const expected = "A1=page Page2 A2=tab 1 A3=spin 1 B1=after";
  if (values.join(" ") !== expected) throw new Error(`expected ${expected}`);
}

async function controls() {
  const form = JSON.parse(await js(`JSON.stringify((() => {
    const win = document.querySelector(".dnacalc-uf-window");
    const box = win.getBoundingClientRect();
    return {
      caption: win.querySelector(".dnacalc-uf-title span").textContent,
      width: box.width, height: box.height,
      controls: Array.from(win.querySelectorAll("[data-control]"), n => n.getAttribute("data-control")),
      label: win.querySelector('[data-control="Label1"]').textContent,
      list: Array.from(win.querySelectorAll('[data-control="ListBox1"] option'), o => o.textContent)
    };
  })())`));
  console.log("shown:", JSON.stringify(form));
  for (const name of ["Label1", "TextBox1", "CheckBox1", "OptionButton1", "OptionButton2", "ListBox1", "ComboBox1", "CommandButton1", "CommandButton2", "Frame1", "OptionButton3"]) {
    if (!form.controls.includes(name)) throw new Error(`${name} is not drawn: ${form.controls}`);
  }
  if (form.label !== "Your name") throw new Error(`Initialize did not set Label1: ${form.label}`);
  if (form.list.join() !== "Red,Green,Blue") throw new Error(`Initialize did not fill ListBox1: ${form.list}`);
  await shot("01-controls-shown.png");

  // The person types and rubs out a letter, then clicks the check box: BeforeUpdate cancels, so the
  // focus stays in the box and the click does not tick.
  await click(control("TextBox1", "input"));
  await page.type("x");
  await page.key("Backspace");
  await click(control("CheckBox1", "input"));
  await until("BeforeUpdate keeps the focus", () => js(`document.querySelector('[data-control="Label1"]').textContent === "Name needed"
    && document.activeElement === document.querySelector('[data-control="TextBox1"] input')
    && !document.querySelector('[data-control="CheckBox1"] input').checked`));
  await shot("02-before-update-cancelled.png");
  // The person types a name: TextBox1_Change sets the label.
  await page.type("Ada");
  await until("Label1 follows the typing", () => js(`document.querySelector('[data-control="Label1"]').textContent === "Hello Ada"`));
  await click(control("CheckBox1", "input"));
  await until("CheckBox1 ticked and Frame1 renamed", () => js(`document.querySelector('[data-control="CheckBox1"] input').checked
    && document.querySelector('[data-control="Frame1"] legend').textContent === "Rush: True"`));
  await click(control("OptionButton2", "input"));
  await until("OptionButton2 on", () => js(`document.querySelector('[data-control="OptionButton2"] input').checked`));
  // Green, the second row of the list box.
  const row = JSON.parse(await js(`(() => {
    const option = document.querySelectorAll('[data-control="ListBox1"] option')[1];
    const box = option.getBoundingClientRect();
    return JSON.stringify({ x: box.left + 10, y: box.top + box.height / 2 });
  })()`));
  for (const type of ["mousePressed", "mouseReleased"]) {
    await page.send("Input.dispatchMouseEvent", { type, x: row.x, y: row.y, button: "left", clickCount: 1 });
  }
  for (const type of ["mousePressed", "mouseReleased"]) {
    await page.send("Input.dispatchMouseEvent", { type, x: row.x, y: row.y, button: "left", clickCount: 2 });
  }
  await until("Green picked", () => js(`document.querySelector('[data-control="ListBox1"] select').selectedIndex === 1`));
  await click(control("ComboBox1", "input"));
  await page.type("Large");
  await shot("03-controls-filled.png");

  // OK: the handler writes the values and unloads the form; the macro goes on.
  await click(control("CommandButton1", "button"));
  await until("the form closes", () => js(`!document.querySelector(".dnacalc-uf-window")`));
  await until("B1 after Show returns", async () => (await cell("B1")) === "after");
  const values = [];
  for (const address of ["A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "B3"]) values.push(`${address}=${await cell(address)}`);
  console.log("cells:", values.join(" "));
  const expected = "A1=Ada A2=TRUE A3=Green A4=Large A5=TRUE A6=Hello Ada B1=after B2=left Ada B3=double Green";
  await shot("04-after-ok.png");
  if (values.join(" ") !== expected) throw new Error(`expected ${expected}`);
}
