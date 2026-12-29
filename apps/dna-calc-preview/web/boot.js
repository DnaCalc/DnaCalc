import "./form-carrier.js";
import "./calcforms.js";
import "./own-forms.js";
import "./userform.js";

window.__dnacalcPreviewFaults = [];
window.addEventListener("error", event => window.__dnacalcPreviewFaults.push(event.message));
window.addEventListener("unhandledrejection", event => window.__dnacalcPreviewFaults.push(String(event.reason)));
document.addEventListener("securitypolicyviolation", event => {
  const { violatedDirective, sourceFile, lineNumber, columnNumber, sample } = event;
  window.__dnacalcPreviewFaults.push(`${violatedDirective} at ${sourceFile}:${lineNumber}:${columnNumber} ${sample}`);
});
window.__dnaClassicWorker = new URL("./worker.js", import.meta.url).href;
// In a browser the workbook's program loads beside the page's instead of after it. It waits there for the page.
if (!window.__dnacalcNative) {
  const worker = window.__dnaEarlyWorker = new Worker(window.__dnaClassicWorker, { type: "module", name: "dnacalc-skin-v1" });
  worker.addEventListener("error", event => { worker.__dnaFault = event.message || "The workbook's program did not load"; });
}
// The page in which an add-in's task pane runs, sealed off from this one.
window.__dnaOfficeFrame = new URL("./office-frame.html", import.meta.url).href;
window.__dnaExtensionWorker = new URL("./extension-worker.js", import.meta.url).href;
try {
  const theme = localStorage.getItem("dna-theme");
  if (theme) document.documentElement.setAttribute("data-dna-theme", theme);
} catch {}
// The desktop program begins its next start with this page's colors, and reads the workbook while the page prepares itself.
const program = window.chrome?.webview;
if (program) {
  const style = getComputedStyle(document.documentElement);
  const colors = ["--dna-paper", "--dna-ink", "--dna-accent"].map(name => style.getPropertyValue(name).trim());
  const system = document.documentElement.hasAttribute("data-dna-theme") ? [] : [matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"];
  program.postMessage(`desktop:look-at-start:${[...colors, ...system].join(" ")}`);
  // How high a task pane beside the sheet is. An add-in can ask before the first one is drawn.
  const measure = () => {
    const stage = document.querySelector(".dna-book-stage");
    if (!stage) return void setTimeout(measure, 500);
    new ResizeObserver(() => {
      const { height } = stage.getBoundingClientRect();
      if (height > 0) program.postMessage(`desktop:pane-room:${Math.round(height)}`);
    }).observe(stage);
  };
  measure();
}
// A slow first start says what it waits for. A program has its files with it.
if (!window.__dnacalcNative) {
  setTimeout(() => {
    const loading = document.getElementById("dna-classic-loading");
    if (loading) loading.textContent = "Loading DNA Calc into your browser. The next start will be faster.";
  }, 2500);
}
// Carlito has Calibri's widths. Only Office sees the fonts that come with it on a Mac, so without these files a page there
// would measure Calibri's texts in Helvetica. A computer that has Calibri fetches none. A text is measured as soon as it is
// there, so the fonts come first. They are not in the stylesheet, because WebKit unloads those when a style changes.
const fonts = Promise.allSettled([
  ["Regular", "", {}],
  ["Bold", " Bold", { weight: "700" }],
  ["Italic", " Italic", { style: "italic" }],
  ["BoldItalic", " Bold Italic", { style: "italic", weight: "700" }],
].map(([file, name, look]) => {
  const own = ["Calibri", "Carlito"].map(family => `local("${family}${name}"), local("${family}-${file}")`).join(", ");
  const font = new FontFace("Carlito", `${own}, url("${new URL(`./Carlito-${file}.ttf`, import.meta.url)}")`, look);
  document.fonts.add(font);
  return font.load();
}));
const file = fetch(new URL("./dna-calc-preview-web_bg.wasm", import.meta.url));
if (program) file.then(() => program.postMessage("desktop:prepare"), () => {});
import("./dna-calc-preview-web.js")
  .then(glue => Promise.race([fonts, new Promise(late => setTimeout(late, 5000))]).then(() => glue))
  .then(glue => glue.default({ module_or_path: file }))
  .catch(error => {
    window.__dnacalcPreviewFaults.push(String(error));
    const loading = document.getElementById("dna-classic-loading");
    if (loading) loading.textContent = "DNA Calc did not load. Reload the page to try again.";
    document.querySelector(".dna-loading-bar")?.remove();
  });
