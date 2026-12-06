// DNA OneCalc's start: the fault record, then the app. A module of its own beside the wasm-bindgen
// output, so the page needs no inline script and runs under a strict script-src (dc-ysl.3).
//
// Every uncaught error, unhandled rejection and Content-Security-Policy violation is recorded, so
// a trap the app cannot report itself (a panic in a reactive effect shows only as
// "RuntimeError: unreachable") is still seen by the browser smoke test
// (`cargo xtask app smoke onecalc`), which reads this list.
window.__onecalcFaults = window.__onecalcFaults || [];
var faults = window.__onecalcFaults;
// The theme the user chose in either app (dna_formula_ui::theme), applied before the app loads.
try {
  var theme = window.localStorage.getItem("dna-theme");
  if (theme) { document.documentElement.setAttribute("data-dna-theme", theme); }
} catch (error) {
  // No storage (a private window may refuse it): the system's theme.
}
window.addEventListener("error", function (event) {
  faults.push("error: " + (event.error && event.error.stack ? event.error.stack : event.message));
});
window.addEventListener("unhandledrejection", function (event) {
  var reason = event.reason;
  faults.push("unhandledrejection: " + (reason && reason.stack ? reason.stack : String(reason)));
});
document.addEventListener("securitypolicyviolation", function (event) {
  faults.push("csp: " + event.violatedDirective + " blocked " + (event.blockedURI || "inline") +
    " at " + event.sourceFile + ":" + event.lineNumber);
});

function loading() {
  return document.getElementById("onecalc-loading");
}

// The cold start (dc-iopjy, fxi1 pick 21): the page shell holds a plain labelled textarea, so a
// visitor can type before the engine arrives. Here it gets the formula the app will open (a
// link's, else the saved draft's, else the page's own example); the app adopts the text and the
// caret on mount if the visitor has typed. A failed load leaves the text in place to copy.
(function () {
  var field = document.getElementById("onecalc-cold");
  if (!field) { return; }
  var formula = null;
  var link = document.getElementById("onecalc");
  var hash = (link && link.getAttribute("data-link")) || window.location.hash || "";
  if (hash.indexOf("#f=") === 0) {
    try { formula = decodeURIComponent(hash.slice(3).split("&")[0]); } catch (error) { formula = null; }
  }
  if (formula === null && document.body.hasAttribute("data-onecalc-standalone")) {
    try {
      var saved = JSON.parse(window.localStorage.getItem("dna-formula-explorer:1") || "null");
      if (saved && typeof saved.formula === "string" && saved.formula !== "") { formula = saved.formula; }
    } catch (error) {
      // No storage, or a draft from another version: the page's example.
    }
  }
  if (formula !== null) {
    field.value = formula;
    var caption = document.getElementById("onecalc-cold-caption");
    if (caption) { caption.hidden = true; }
  }
  field.addEventListener("input", function () { field.setAttribute("data-touched", "true"); });
})();

// The glue is imported only after the listeners are in place, relative to this file, so the page
// may put both in an asset folder of their own.
import("./dna-onecalc-web.js")
  .then(function (glue) {
    return glue.default({ module_or_path: new URL("./dna-onecalc-web_bg.wasm", import.meta.url) });
  })
  .then(function (exports) {
    // The module's linear memory (see DNA Calc's boot.js): the wasm shadow stack's depth shows in it.
    window.__onecalcMemory = exports && exports.memory;
    var element = loading();
    if (element) { element.remove(); }
  })
  .catch(function (error) {
    faults.push("load: " + (error && error.stack ? error.stack : String(error)));
    var status = document.getElementById("onecalc-cold-status");
    if (status) {
      status.textContent = "The calculation engine did not load (" + error + "). Your formula is still here to copy; reload to try again.";
    } else {
      var element = loading();
      if (element) { element.textContent = "DNA Calc - Formula Explorer did not load: " + error; }
    }
  });
