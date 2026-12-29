import init from "./dna-calc-preview-worker-web.js";

// The add-ins' own Worker script, for calc-js-host.
self.__dnaAddinWorker = new URL("./browser_worker.js", import.meta.url).href;

// A file that is published beside this script. The program waits for it: the JIT's MSForms library ("forms.code") when a
// project needs it for the first time, and the fonts when a macro first asks where the texts of a chart stand.
self.__dnaOwnFile = name => {
  const url = new URL(`./${name}`, import.meta.url);
  const request = new XMLHttpRequest();
  request.open("GET", url, false);
  // A stalled download must also let the local JIT take over.
  request.timeout = 10_000;
  request.responseType = "arraybuffer";
  try {
    request.send();
  } catch (error) {
    if (error.name === "TimeoutError") throw new Error(`${name} request timed out`);
    throw error;
  }
  if (request.status !== 200) throw new Error(`${name} returned HTTP ${request.status}`);
  if (request.responseURL !== url.href) throw new Error(`${name} was redirected`);
  return new Uint8Array(request.response);
};

const program = new URL("./dna-calc-preview-worker-web_bg.wasm", import.meta.url);
const compiled = WebAssembly.compileStreaming(fetch(program)).catch(() => program);

// The page first sends its channel for UserForms and the memory for add-ins' dialog boxes (form-carrier.js), which the
// program looks for when it starts. While the page is busy its messages wait there, so the program starts only once that one is here.
const pending = [];
const greeted = new Promise(resolve => {
  self.addEventListener("message", function queue(event) {
    if (event.ports.length) {
      self.__dnaForms = event.ports[0];
      self.__dnaDialog = event.data.dialog;
    } else pending.push(event);
    resolve(() => self.removeEventListener("message", queue));
  });
});
(async () => {
  const done = await greeted;
  await init({ module_or_path: await compiled });
  done();
  for (const event of pending) self.onmessage(event);
})().catch(error => {
  self.postMessage(JSON.stringify({ schema: 1, request: 0, message: { Failure: { Transport: String(error) } } }));
});
