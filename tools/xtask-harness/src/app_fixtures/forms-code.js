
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
