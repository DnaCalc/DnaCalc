
// Appended to worker.js by the smoke server only. Observe the worker's real resource
// requests and warnings, and ask the live session about its JIT after the click.
import { forms_code_usage } from "./dna-calc-preview-worker-web.js";
const probe = new BroadcastChannel("forms.code");
// Predict the engine from the worker's capabilities, independently of what it loaded.
const jspi = typeof WebAssembly.Suspending === "function" && typeof WebAssembly.promising === "function";
const warnings = [];
const warn = console.warn;
console.warn = (...args) => {
  if (String(args[0]).includes("stored code of the forms library")) warnings.push(String(args[0]));
  warn(...args);
};
probe.onmessage = ({ data }) => {
  const requests = performance.getEntriesByType("resource").filter(e => e.name.endsWith("/forms.code"));
  probe.postMessage({ phase: data, jspi, requests: requests.length, warnings, made: JSON.parse(forms_code_usage()) });
};
// A fault of the program in its own words and with its functions' names: the page hears only the message.
const told = error => {
  const words = String(error?.message ?? error);
  return words.includes(" in ") ? error : new Error(`${words} in ${String(error?.stack).replace(/\s+/g, " ").slice(0, 3000)}`);
};
const report = self.reportError.bind(self);
self.reportError = error => report(told(error));
const timer = self.setTimeout.bind(self);
self.setTimeout = (task, ...rest) => timer((...given) => {
  try {
    return task(...given);
  } catch (error) {
    throw told(error);
  }
}, ...rest);
// Safari lets timers come while the program waits for a file. Every browser does so here.
const ticks = [];
const every = self.setInterval.bind(self);
self.setInterval = (task, ...rest) => {
  ticks.push(task);
  return every(task, ...rest);
};
const send = XMLHttpRequest.prototype.send;
XMLHttpRequest.prototype.send = function (...given) {
  for (const tick of ticks) {
    try {
      tick();
    } catch (error) {
      self.reportError(error);
    }
  }
  return send.apply(this, given);
};
