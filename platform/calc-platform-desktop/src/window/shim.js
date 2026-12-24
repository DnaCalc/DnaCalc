// WebView2's message object for a page in wry's view, so that one desktop-bridge.js serves both. The program calls
// `__dnacalcPost` with each of its messages.
(function () {
  "use strict";
  var listeners = [];
  var ipc = window.ipc;
  var webview = {
    postMessage: function (message) { ipc.postMessage(message); },
    addEventListener: function (type, listener) { if (type === "message") { listeners.push(listener); } },
    removeEventListener: function (type, listener) {
      var at = type === "message" ? listeners.indexOf(listener) : -1;
      if (at >= 0) { listeners.splice(at, 1); }
    }
  };
  window.chrome = window.chrome || {};
  Object.defineProperty(window.chrome, "webview", { value: Object.freeze(webview) });
  Object.defineProperty(window, "__dnacalcPost", {
    value: function (data) {
      listeners.slice().forEach(function (listener) {
        try { listener({ data: data }); } catch (error) { window.reportError(error); }
      });
    }
  });
})();
