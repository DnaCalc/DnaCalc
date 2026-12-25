// Runs in an add-in's web page before any of its own scripts: what WebView2 gives a page beyond messages, over the
// library's channel (xlcall.h). `navigation` and `address` stand before it, from CoreWebView2.cs.
const { library } = chrome.webview, waiting = new Map();
let last = 0;
const ask = what => new Promise((done, failed) => {
  waiting.set(++last, { done, failed });
  library.post({ ...what, id: last });
});

library.heard = ({ run, code, id, error, value }) => {
  if (run !== undefined) {
    // As ExecuteScriptAsync: the JSON of the value, and "null" where there is none or the script failed.
    let result;
    try { result = JSON.stringify((0, eval)(code)); } catch (fault) { console.error(fault); }
    library.post({ ran: run, result: result ?? "null" });
    return;
  }
  const { done, failed } = waiting.get(id);
  waiting.delete(id);
  if (error !== undefined) failed(new Error(error));
  else done(value);
};

// An object of the add-in: each member is asked for when it is awaited, called or set.
const received = value => {
  if (Array.isArray(value)) return value.map(received);
  return value?.object === undefined ? value : object({ object: value.object }, []);
};
const sent = value => {
  if (typeof value === "function") throw new TypeError("The add-in's objects take no functions.");
  return value === undefined ? null : value;
};
const object = (root, path) => {
  const call = (names, values) => ask({ ...root, path: names, call: values.map(sent) }).then(received);
  const get = names => ask({ ...root, path: names }).then(received);
  const set = (names, value) => ask({ ...root, path: names, set: sent(value) });
  const own = {
    getHostProperty: name => get([...path, name]),
    setHostProperty: (name, value) => set([...path, name], value),
    applyHostFunction: (_, values) => call(path, [...values]),
  };
  return new Proxy(function () {}, {
    get(_, name) {
      if (typeof name === "symbol") return undefined;
      // An object that has come is no promise. A member is one, of its value.
      if (name === "then") return path.length ? (done, failed) => get(path).then(done, failed) : undefined;
      return own[name] ?? object(root, [...path, name]);
    },
    set(_, name, value) { set([...path, name], value); return true; },
    apply: (_, self, values) => call(path, values),
  });
};
chrome.webview.hostObjects = new Proxy({}, {
  get(_, name) {
    if (name === "sync") throw new Error("hostObjects.sync works in Excel for Windows alone. Use hostObjects with await.");
    return typeof name === "symbol" || name === "then" ? undefined : object({ name }, []);
  },
});

// The files that the add-in gave beside the page.
const own = reference => {
  try {
    const url = new URL(reference instanceof Request ? reference.url : reference, address);
    return url.origin === new URL(address).origin ? url : undefined;
  } catch { return undefined; }
};
const fetched = window.fetch;
window.fetch = async (reference, options) => {
  // A relative one is relative to the page, which this frame's own address does not say.
  const url = own(reference);
  if (!url) return fetched(reference, options);
  const file = await ask({ file: url.href });
  if (file === null) return new Response("", { status: 404 });
  return new Response(Uint8Array.from(atob(file), letter => letter.charCodeAt(0)));
};
addEventListener("click", event => {
  const link = event.target.closest?.("a[href]");
  const reference = link?.getAttribute("href");
  if (!link || event.defaultPrevented || reference.startsWith("#")) return;
  event.preventDefault();
  library.post({ go: new URL(reference, address).href });
});
addEventListener("DOMContentLoaded", () => library.post({ content: navigation, title: document.title }));
addEventListener("load", () => library.post({ loaded: navigation, title: document.title }));
