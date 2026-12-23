import init from "./dna-calc-preview-worker-web.js";

// The add-ins' own Worker script, for calc-js-host.
self.__dnaAddinWorker = new URL("./browser_worker.js", import.meta.url).href;

const pending = [];
const queue = event => {
  // The page's channel for UserForms (form-carrier.js), which the worker looks for when it starts.
  if (event.ports.length) self.__dnaForms = event.ports[0];
  else pending.push(event);
};
self.addEventListener("message", queue);
init({ module_or_path: new URL("./dna-calc-preview-worker-web_bg.wasm", import.meta.url) }).then(() => {
  self.removeEventListener("message", queue);
  for (const event of pending) self.onmessage(event);
}).catch(error => {
  self.postMessage(JSON.stringify({ schema: 1, request: 0, message: { Failure: { Transport: String(error) } } }));
});
