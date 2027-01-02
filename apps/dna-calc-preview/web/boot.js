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
  const colors = ["--dna-paper", "--dna-ink", "--dna-accent", "--dna-chrome", "--dna-chrome-ink"].map(name => style.getPropertyValue(name).trim());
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
const STYLES = [
  ["Regular", "", {}],
  ["Bold", " Bold", { weight: "700" }],
  ["Italic", " Italic", { style: "italic" }],
  ["BoldItalic", " Bold Italic", { style: "italic", weight: "700" }],
];
const beside = name => `url("${new URL(`./${name}`, import.meta.url)}")`;
const installed = (family, file, name) => `local("${family}${name}"), local("${family.replaceAll(" ", "")}-${file}")`;
const carlito = STYLES.map(([file, name, look]) => {
  const own = ["Calibri", "Carlito"].map(family => installed(family, file, name)).join(", ");
  const font = new FontFace("Carlito", `${own}, ${beside(`Carlito-${file}.ttf`)}`, look);
  document.fonts.add(font);
  return font.load();
});
// Aptos is Office's alone, and nothing may hand it on. So the page draws it from the first of these that there is: the font
// installed on this computer, the file that Office downloaded for itself (only the program can read it, and only for its own
// window), or Morrow Sans, which comes with DNA Calc and is as wide. Who prefers Morrow Sans gets it anyway
// (docs/design/COMPATIBILITY.md).
const MORROW = {
  "Aptos Narrow": ["MorrowSansNarrow", ["Regular", "Bold", "Italic", "BoldItalic"]],
  "Aptos": ["MorrowSans", ["Regular", "Bold"]],
  "Aptos Display": ["MorrowSansDisplay", ["Regular", "Bold"]],
};
const office = (family, style) => {
  const name = [...family].map(letter => letter.codePointAt(0).toString(16)).join(".");
  return `url("${new URL(`./office-font.ttf?face=${name}&size=1&style=${style}&of=`, document.baseURI)}")`;
};
const loads = (source, look) => new FontFace("dna-probe", source, look).load().then(() => true, () => false);
window.__dnacalcFonts = {
  /// Where Aptos comes from: "installed", "office" or "own", which is Morrow Sans.
  source: "own",
  faces: [],
  async use(own) {
    let source = "own";
    if (!own && await loads(installed("Aptos Narrow", "Regular", ""))) source = "installed";
    else if (!own && window.__dnacalcNative && await loads(office("Aptos Narrow", 0))) source = "office";
    const faces = Object.entries(MORROW).flatMap(([family, [file, styles]]) => STYLES.flatMap(([style, name, look], index) => {
      const from = [];
      if (source === "installed") from.push(installed(family, style, name));
      if (source === "office") from.push(office(family, index));
      if (styles.includes(style)) from.push(beside(`${file}-${style}.woff2`));
      return from.length ? [new FontFace(family, from.join(", "), look)] : [];
    }));
    this.faces.forEach(face => document.fonts.delete(face));
    faces.forEach(face => document.fonts.add(face));
    Object.assign(this, { source, faces });
    // The rest come when a text needs them.
    await Promise.allSettled(faces.slice(0, 2).map(face => face.load()));
    window.dispatchEvent(new Event("dnacalc-fonts"));
  },
  /// Whether the page can draw in this family.
  has(family) {
    const context = this.context ??= document.createElement("canvas").getContext("2d");
    const width = font => { context.font = font; return context.measureText("mmmwwwiil10@").width; };
    return ["monospace", "serif"].some(other => width(`72px ${JSON.stringify(family)}, ${other}`) !== width(`72px ${other}`));
  },
};
let prefersOwn = false;
try { prefersOwn = localStorage.getItem("dnacalc.fonts") === "own"; } catch { /* Without storage there is no choice. */ }
const fonts = Promise.allSettled([...carlito, window.__dnacalcFonts.use(prefersOwn)]);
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
