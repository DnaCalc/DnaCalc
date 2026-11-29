const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { runInNewContext } = require("node:vm");
const test = require("node:test");

test("shared tile delivery preserves order, channel and bytes before releasing the buffer", () => {
  const listeners = new Map();
  const fire = (type, event) => {
    for (const listener of listeners.get(type) || []) listener(event);
  };
  const posted = [];
  const buffer = new Uint8Array([0, 7, 255]).buffer;
  let releases = 0;
  const host = {
    addEventListener(type, listener) {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type).add(listener);
    },
    removeEventListener(type, listener) { listeners.get(type)?.delete(listener); },
    postMessage(message) { posted.push(message); },
    releaseBuffer(released) { assert.equal(released, buffer); releases++; }
  };
  const window = { chrome: { webview: host }, Worker: function () {} };
  runInNewContext(readFileSync(require.resolve("../web/desktop-bridge.js"), "utf8"), {
    window, document: { currentScript: null }, Uint8Array
  });

  const first = new window.Worker("worker.js");
  const second = new window.Worker("worker.js");
  const received = [];
  first.onmessage = event => received.push(event.data);
  second.onmessage = event => {
    const [control, bytes] = event.data;
    assert.equal(releases, 0);
    received.push([control, Array.from(new Uint8Array(bytes))]);
  };

  fire("message", { data: "ready" });
  fire("sharedbufferreceived", { additionalData: { text: "@1\u0002tiles" }, getBuffer: () => buffer });
  assert.deepEqual(posted, ["hello", "@1\u0002hello"]);
  assert.deepEqual(received, ["ready", ["tiles", [0, 7, 255]]]);
  assert.equal(releases, 1);
});

test("level-1 skin worker sends skin-v1 handshake and keeps extension workers native", () => {
  const listeners = new Map();
  const fire = (type, event) => {
    for (const listener of listeners.get(type) || []) listener(event);
  };
  const posted = [];
  const nativeCalls = [];
  const buffer = new Uint8Array([1, 2, 3, 4]).buffer;
  let releases = 0;
  const host = {
    addEventListener(type, listener) {
      if (!listeners.has(type)) listeners.set(type, new Set());
      listeners.get(type).add(listener);
    },
    removeEventListener(type, listener) { listeners.get(type)?.delete(listener); },
    postMessage(message) { posted.push(message); },
    releaseBuffer(released) { assert.equal(released, buffer); releases++; }
  };
  function NativeWorker(url, options) {
    nativeCalls.push([url, options]);
    this.isNative = true;
  }
  const window = {
    chrome: { webview: host },
    Worker: NativeWorker,
    __dnaClassicWorker: "https://dnacalc.app/worker.js",
    __dnaExtensionWorker: "https://dnacalc.app/extension-worker.js",
  };
  runInNewContext(readFileSync(require.resolve("../web/desktop-bridge.js"), "utf8"), {
    window, document: { currentScript: null }, Uint8Array
  });

  const skin = new window.Worker("https://dnacalc.app/worker.js", { type: "module", name: "dnacalc-skin-v1" });
  const ext = new window.Worker("https://dnacalc.app/extension-worker.js", { type: "module" });
  assert.equal(ext.isNative, true);
  assert.equal(nativeCalls.length, 1);
  assert.deepEqual(posted, ["hello:skin-v1"]);

  const received = [];
  skin.onmessage = event => {
    if (Array.isArray(event.data)) {
      received.push([event.data[0], Array.from(new Uint8Array(event.data[1]))]);
    } else {
      received.push(event.data);
    }
  };
  const tileEnvelope = JSON.stringify({ schema: 1, request: 0, message: { Tile: { id: 1 } } });
  fire("sharedbufferreceived", { additionalData: { text: tileEnvelope }, getBuffer: () => buffer });
  assert.deepEqual(received, [[tileEnvelope, [1, 2, 3, 4]]]);
  assert.equal(releases, 1);
});
