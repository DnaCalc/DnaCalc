// Captures Classic, Inspector, Notebook and App from a local classic-preview bundle with a small loan model typed in.
// Build and serve: cargo xtask app bundle classic-preview --out <dir>; python3 -m http.server 8731 --directory <dir>
// Run: CHROME=<chromium> OUT=<dir> bun views.mjs [url] [dark]
import { browser } from "./cdp.mjs";
const out = process.env.OUT ?? `${process.env.HOME}/codex-runs/skg1/shots`;
const url = process.argv[2] ?? "http://127.0.0.1:8731/";
const dark = process.argv[3] === "dark";
const b = await browser(1280, 760, 1, dark);
await b.goto(url, 15000);
const q = (sel) => b.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return 'missing'; e.click(); return 'clicked'; })()`);
const text = (label) => b.eval(`(() => { const e = [...document.querySelectorAll('button')].find(x => x.textContent.trim() === ${JSON.stringify(label)}); if (!e) return 'missing ' + ${JSON.stringify(label)}; e.click(); return 'clicked ' + ${JSON.stringify(label)}; })()`);
const rows = [["Loan", "250000"], ["Rate", "0.065"], ["Years", "30"], ["Payment", "=PMT(B2/12,B3*12,-B1)"], ["Total paid", "=B4*B3*12"], ["Interest", "=B5-B1"]];
// Enter each cell through the name box, then the formula bar, as a person would.
for (let r = 0; r < rows.length; r++) for (let c = 0; c < 2; c++) {
  const addr = `${"AB"[c]}${r + 1}`;
  await b.eval(`(() => { const n = document.querySelector('.dna-book-name'); n.focus(); n.select?.(); })()`);
  await b.type(addr); await b.key("Enter"); await b.sleep(150);
  await b.eval(`document.querySelector('[data-dnacalc=formula-bar]').focus()`);
  await b.type(rows[r][c]); await b.key("Enter"); await b.sleep(300);
}
await b.eval(`(() => { const n = document.querySelector('.dna-book-name'); n.focus(); n.select?.(); })()`);
await b.type("B4"); await b.key("Enter"); await b.sleep(500);
console.log("probe", await b.eval("JSON.stringify(window.__dnaProbe()).slice(0, 400)"));
await b.shot(`${out}/classic${dark ? "-dark" : ""}.png`);
for (const view of ["inspector", "notebook", "app", "map"]) {
  console.log(view, await q(`[data-command='view.${view}']`));
  await b.sleep(1500);
  if (view === "notebook") { console.log(await text("Start with selected cells")); await b.sleep(1200); }
  await b.shot(`${out}/${view}${dark ? "-dark" : ""}.png`);
  console.log(view, "view=", await b.eval("window.__dnaProbe().view"));
}
// Forms maker, with the selected cell added to the page.
await q("[data-command='view.classic']"); await b.sleep(500);
console.log(await text("Forms maker")); await b.sleep(1500);
await b.shot(`${out}/forms${dark ? "-dark" : ""}.png`);
console.log(await text("Create App page")); await b.sleep(1500);
await b.shot(`${out}/forms-page${dark ? "-dark" : ""}.png`);
console.log(await b.eval("[...document.querySelectorAll('button')].map(x => x.textContent.trim()).join(' | ')"));
// Studio: open it and try a skin on.
await q("[data-command='view.classic']"); await b.sleep(500);
console.log(await q("[data-command='studio.open']")); await b.sleep(1000);
await b.shot(`${out}/studio${dark ? "-dark" : ""}.png`);
// Try the declared skin on: paste the example manifest into the Studio and press Try on.
const manifest = (await import("node:fs")).readFileSync(new URL("../examples/calm-review.dnaskin.json", import.meta.url), "utf8");
await b.eval(`(() => { const f = document.querySelector('[data-dnacalc=skin-source]'); f.value = ${JSON.stringify(manifest)}; f.dispatchEvent(new Event('input', { bubbles: true })); })()`);
await b.sleep(500);
console.log(await q("[data-command='studio.try-on']")); await b.sleep(1500);
console.log(await b.eval("document.querySelector('[data-dnacalc=skin-try-on]')?.innerText ?? 'no banner'"));
await b.shot(`${out}/tryon${dark ? "-dark" : ""}.png`);
await b.close();
