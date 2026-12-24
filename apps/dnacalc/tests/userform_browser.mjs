// Native-only: runs dnacalc serve and uses a workbook's UserForm in headless Chromium as a person does (dc-3ir9d).
// CHROME=<chromium> bun apps/dnacalc/tests/userform_browser.mjs [--dnacalc] target/debug/dnacalc <page bundle> <workbook.xlsm> [shots dir]
// The form runs on the CalcForms library, which draws it on a canvas (with --dnacalc on the older code): the person uses the
// places where the designer put the controls, and the cells must come out the same.
// The workbook's Workbook_Open shows UserForm1 (apps/dnacalc/tests/fixtures/userforms/controls.xlsm: Label1, TextBox1, CheckBox1,
// OptionButton1-3, ListBox1, ComboBox1, CommandButton1 (Default), CommandButton2 (Cancel), Frame1); OK writes the
// controls' values to A1:A6 and unloads the form, and the macro then writes B1. TextBox1's BeforeUpdate keeps the focus
// while the box is empty (Cancel), its Exit writes B2, and a double click on a ListBox1 row writes B3.
// With pages.xlsm (Excel's saved form with one of every control) it turns a MultiPage page, a TabStrip tab and a
// SpinButton, whose handlers write A1:A3, holds the SpinButton's arrow down, and closes with CommandButton1.
// With sheet-controls.xlsm (not with --dnacalc) it uses the ActiveX controls on a sheet, whose code writes A1:A4 and E1.
// With sheet-buttons.xlsm it uses Forms controls and a shape on a sheet: macros write A1:A3, the linked cells are B1:B4.
// With messages.xlsm (not with --dnacalc) the form's code asks with a MsgBox while it is created and in a click.
import { spawn } from "node:child_process";
import { resolve, join, basename } from "node:path";
import { mkdirSync } from "node:fs";
import { browser } from "../../../docs/guide/skinning/shots/cdp.mjs";

const args = process.argv.slice(2);
const calcforms = args[0] !== "--dnacalc";
const [binary, assets, workbook, shots] = args.slice(calcforms ? 0 : 1);
if (!binary || !assets || !workbook) throw new Error("Supply the dnacalc binary, the page bundle and the workbook");
if (shots) mkdirSync(shots, { recursive: true });

function serve() {
  const child = spawn(resolve(binary), ["serve", "--assets", resolve(assets), "--macro-level", "guarded", "--forms", calcforms ? "calcforms" : "dnacalc"], { stdio: ["ignore", "pipe", "inherit"] });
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
const cell = (address) => js(`document.querySelector('[data-cell="${address}"]')?.textContent ?? null`);
const control = (name, inner = "input, select, textarea, button, legend, div") => `.dnacalc-uf-window [data-control="${name}"] ${inner}`;

try {
  const url = await server.ready;
  await page.goto(url, 3000);
  await until("the grid", () => js(`Boolean(document.querySelector('[data-dnacalc="grid"]'))`));
  // Open the workbook through the page's own file input, as the Open button's picker does.
  const { root } = await page.send("DOM.getDocument", { depth: -1, pierce: true });
  const { nodeId } = await page.send("DOM.querySelector", { nodeId: root.nodeId, selector: 'input[type="file"][accept*=".xlsm"]' });
  if (!nodeId) throw new Error("no workbook file input in the page");
  await page.send("DOM.setFileInputFiles", { nodeId, files: [resolve(workbook)] });
  if (basename(workbook) === "messages.xlsm") await message("Before the form", "Yes");
  const sheet = basename(workbook).startsWith("sheet-");
  if (!sheet) await until("the form", () => js(`Boolean(document.querySelector(".dnacalc-uf-window"))`));
  await page.sleep(400);
  if (sheet) {
    await (basename(workbook) === "sheet-buttons.xlsm" ? sheetButtons() : sheetControls());
  } else if (basename(workbook) === "messages.xlsm") {
    await press(318, 18);
    await message("On the form", "OK");
    await closedWith(["A1", "A2"], "A1=6 3 A2=1");
  } else if (basename(workbook) === "pages.xlsm") {
    await (calcforms ? drawnPages() : pages());
  } else if (calcforms) {
    await drawnControls();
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

// A point of a form that is drawn, in points from its client area's corner, for a real mouse.
async function place(x, y) {
  const box = JSON.parse(await js(`(() => {
    const { left, top } = document.querySelector(".dnacalc-uf-client canvas").getBoundingClientRect();
    return JSON.stringify({ left, top });
  })()`));
  return { x: box.left + x * 96 / 72, y: box.top + y * 96 / 72 };
}

async function press(x, y, clickCount = 1) {
  const at = await place(x, y);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...at });
  for (let count = 1; count <= clickCount; count++) {
    for (const type of ["mousePressed", "mouseReleased"]) {
      await page.send("Input.dispatchMouseEvent", { type, ...at, button: "left", clickCount: count });
    }
  }
  await page.sleep(300);
}

// Answer a MsgBox: it goes away, also when a form is open behind it.
async function message(text, button) {
  const shown = `[...document.querySelectorAll("dialog")].find(box => box.innerText.includes(${JSON.stringify(text)}))`;
  await until(`the message "${text}"`, () => js(`Boolean(${shown})`));
  await js(`[...${shown}.querySelectorAll("button")].find(node => node.innerText.trim() === ${JSON.stringify(button)}).click()`);
  await until(`the message "${text}" to go away`, () => js(`!(${shown})`), 50);
}

async function closedWith(addresses, expected) {
  await until("the form closes", () => js(`!document.querySelector(".dnacalc-uf-window")`));
  await until("B1 after Show returns", async () => (await cell("B1")) === "after");
  const values = [];
  for (const address of addresses) values.push(`${address}=${await cell(address)}`);
  console.log("cells:", values.join(" "));
  const said = values.join(" ");
  if (expected instanceof RegExp ? !expected.test(said) : said !== expected) throw new Error(`expected ${expected}`);
}

// Select the box's whole text and copy it: it must be on the browser's clipboard. The text stays in the box.
async function copied(expected) {
  await page.send("Browser.grantPermissions", { permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"] });
  for (const [key, code, modifiers] of [["Home", 36, 8], ["c", 67, 2]]) {
    for (const type of ["rawKeyDown", "keyUp"]) {
      await page.send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code, modifiers });
    }
  }
  await until(`"${expected}" on the clipboard`, async () => (await js("navigator.clipboard.readText()")) === expected, 30);
}

// Write with an input method: its text shows over the box while it is composed, and enters it at the end.
async function composed(text) {
  const box = `document.querySelector('.dnacalc-uf-reader [data-control="TextBox1"]')`;
  await page.send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
  if (!(await js(`getComputedStyle(${box}).opacity === "1" && ${box}.value === ${JSON.stringify(text)}`))) throw new Error("the text being composed does not show");
  await page.send("Input.insertText", { text });
  await until(`"${text}" in the box`, () => js(`getComputedStyle(${box}).opacity === "0" && ${box}.value === ${JSON.stringify(text)}`), 30);
  for (const _ of text) await page.key("Backspace");
  await until("an empty box", () => js(`${box}.value === ""`), 30);
}

// What the browser tells a screen reader of the form.
async function read() {
  await page.send("Accessibility.enable");
  const { nodes } = await page.send("Accessibility.getFullAXTree");
  const within = new Set(), said = [];
  for (const node of nodes) {
    const role = node.role?.value, name = node.name?.value ?? "";
    if (role === "dialog" || within.has(node.parentId)) within.add(node.nodeId);
    if (!within.has(node.nodeId) || node.ignored || ["dialog", "generic", "StaticText", "InlineTextBox"].includes(role)) continue;
    const of = (key) => node.properties?.find(property => property.name === key)?.value.value;
    const value = node.value?.value, state = of("checked") ?? of("selected");
    said.push(`${role} "${name}"${value ? ` = ${value}` : ""}${state !== undefined ? ` ${state}` : ""}${of("focused") ? " focused" : ""}`);
  }
  return said;
}

async function drawnControls() {
  await shot("01-drawn-shown.png");
  // The same steps as `controls`: a letter typed and rubbed out keeps the focus in the box, and the
  // check box stays clear.
  await press(100, 15);
  await page.type("x");
  await page.key("Backspace");
  await press(12, 39);
  await shot("02-drawn-before-update-cancelled.png");
  await composed("\u65e5\u672c");
  await page.type("Ada");
  await copied("Ada");
  // The check box as a screen reader presses it, and the option button with the mouse.
  await js(`document.querySelector('.dnacalc-uf-reader [data-control="CheckBox1"]').click()`);
  await page.sleep(300);
  await press(12, 75);
  const said = await read();
  for (const line of ['textbox "Hello Ada" = Ada', 'checkbox "CheckBox1" true', 'radio "OptionButton2" true focused', 'button "CommandButton1"']) {
    if (!said.includes(line)) throw new Error(`a screen reader does not hear ${line}:\n${said.join("\n")}`);
  }
  await press(150, 45, 2);
  await press(30, 99);
  await page.type("Large");
  await shot("03-drawn-filled.png");
  await press(40, 132);
  await closedWith(["A1", "A2", "A3", "A4", "A5", "A6", "B1", "B2", "B3"],
    "A1=Ada A2=TRUE A3=Green A4=Large A5=TRUE A6=Hello Ada B1=after B2=left Ada B3=double Green");
}

async function drawnPages() {
  await shot("01-drawn-pages-shown.png");
  await press(56, 163);
  await press(227, 164);
  await press(307, 80);
  // Held, the arrow repeats: first after five times Delay (50 ms), then after each. A release ends it.
  const arrow = await place(307, 80);
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...arrow, button: "left", clickCount: 1 });
  await page.sleep(900);
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...arrow, button: "left", clickCount: 1 });
  await page.sleep(400);
  await shot("02-drawn-pages-used.png");
  await press(318, 18);
  await closedWith(["A1", "A2", "A3", "B1"], /^A1=page Page2 A2=tab 1 A3=spin ([4-9]|1[0-6]) B1=after$/);
}

// A point of a control on the sheet, in points from its corner.
async function onSheet(name, x, y) {
  const box = JSON.parse(await until(name, () => js(`(() => {
    const node = document.querySelector('[data-live-control="${name}"]');
    if (!node) return "";
    const { left, top, width, height } = node.getBoundingClientRect();
    return JSON.stringify({ left, top, width, height });
  })()`)));
  const at = (offset, size) => offset < 0 ? size + offset * 96 / 72 : offset * 96 / 72;
  return { x: box.left + at(x, box.width), y: box.top + at(y, box.height) };
}

async function mouse(type, at) {
  await page.send("Input.dispatchMouseEvent", { type, ...at, ...(type === "mouseMoved" ? {} : { button: "left", clickCount: 1 }) });
}

async function pressAt(at) {
  for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await mouse(type, at);
}

async function holds(address, expected) {
  let last;
  const good = async () => {
    last = await cell(address);
    return expected instanceof RegExp ? expected.test(last ?? "") : last === expected;
  };
  await until(`${address} = ${expected}`, good, 50).catch(error => { throw new Error(`${error.message}, but it holds ${last}`); });
}

// Buttons, a shape with a macro and the other Forms controls.
async function sheetButtons() {
  const at = async (name, act) => {
    const own = `[data-worksheet-control="${name}"], [data-worksheet-shape="${name}"]`;
    return centre(act ? `:is(${own}) [data-act="${act}"]` : own);
  };
  await at("Go");
  await shot("01-sheet-buttons.png");
  await pressAt(await at("Go"));
  await message("Go on?", "Yes");
  await holds("A1", "Go");
  await holds("A2", "6");
  await pressAt(await at("Tick"));
  await holds("A3", "Tick");
  await pressAt(await at("Badge"));
  await holds("A3", "Badge");
  await pressAt(await at("Steps", "inc"));
  await holds("B2", "1");
  // A held arrow goes on.
  const held = await at("Steps", "inc");
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...held, button: "left", clickCount: 1 });
  await until("the held arrow", async () => Number(await cell("B2")) >= 4, 50);
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...held, button: "left", clickCount: 1 });
  await page.sleep(300);
  const stopped = await cell("B2");
  await page.sleep(400);
  if ((await cell("B2")) !== stopped) throw new Error("the arrow goes on after its release");
  await pressAt(await at("Slide", "inc"));
  await holds("B3", "1");
  const right = await at("Slide", "inc");
  await pressAt({ x: right.x - 20, y: right.y });
  await holds("B3", "11");
  const thumb = await at("Slide", "thumb");
  await page.send("Input.dispatchMouseEvent", { type: "mousePressed", ...thumb, button: "left", clickCount: 1 });
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: thumb.x + 400, y: thumb.y, button: "left", buttons: 1 });
  await page.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: thumb.x + 400, y: thumb.y, button: "left", clickCount: 1 });
  await holds("B3", "100");
  await pressAt(await centre(`[data-worksheet-control="Names"] [data-index="1"]`));
  await holds("B4", "2");
  // The browser's own list takes the keys as a person's.
  await js(`document.querySelector('[data-worksheet-choices="Pick"]').focus()`);
  await page.type("f");
  await holds("B1", "3");
  await shot("02-sheet-buttons.png");
}

async function sheetControls() {
  const picture = (name) => js(`document.querySelector('[data-live-control="${name}"] img')?.src ?? ""`);
  const box = await onSheet("RunButton", 10, 7);
  await shot("01-sheet-controls.png");
  const before = await picture("RunButton");
  await pressAt(box);
  await holds("A1", "1");
  await until("the new caption", async () => (await picture("RunButton")) !== before, 50);
  // Typed text, a letter rubbed out, and a copy to the browser's clipboard.
  await pressAt(await onSheet("Words", 40, 7));
  await page.type("figs");
  await page.key("Backspace");
  await holds("A2", "fig");
  await page.send("Browser.grantPermissions", { permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"] });
  for (const [key, code] of [["a", 65], ["c", 67]]) {
    for (const type of ["rawKeyDown", "keyUp"]) {
      await page.send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code, modifiers: 2 });
    }
  }
  await until("fig on the clipboard", async () => (await js("navigator.clipboard.readText()")) === "fig", 30);
  await shot("02-sheet-words.png");
  // The list's third row.
  await pressAt(await onSheet("Pick", -6, 7));
  const list = JSON.parse(await until("the open list", () => js(`(() => {
    const node = document.querySelector("[data-live-control-list]");
    if (!node) return "";
    const { left, top, width, height } = node.getBoundingClientRect();
    return JSON.stringify({ left, top, width, height });
  })()`)));
  await shot("03-sheet-list.png");
  await pressAt({ x: list.left + 20, y: list.top + list.height * 5 / 6 });
  await holds("E1", "fig");
  await until("the list to close", () => js(`!document.querySelector("[data-live-control-list]")`), 50);
  // Held, the arrow repeats; a release ends it.
  const arrow = await onSheet("Steps", -10, 7);
  await mouse("mouseMoved", arrow);
  await mouse("mousePressed", arrow);
  await page.sleep(900);
  await mouse("mouseReleased", arrow);
  // The answer to a repeat sent just before the release may still come.
  await page.sleep(300);
  await holds("A3", /^([4-9]|1[0-7])$/);
  const steps = await cell("A3");
  await page.sleep(400);
  if ((await cell("A3")) !== steps) throw new Error("the arrow goes on after its release");
  await pressAt(await onSheet("Ask", 10, 7));
  await message("Go on?", "Yes");
  await holds("A4", "6");
  // A click on a cell takes the keys back.
  await click('[data-cell="C9"]');
  await page.type("7");
  await page.key("Enter");
  await holds("C9", "7");
  await holds("A2", "fig");
  await shot("04-sheet-used.png");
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
