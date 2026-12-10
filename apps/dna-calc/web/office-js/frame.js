/* The add-in realm receives a single port from the local page. */
(function () {
  'use strict';
  var next = 1, pending = new Map(), port;
  var ready;
  window.__dnaOfficeReady = new Promise(function (resolve) { ready = resolve; });

  function attach(event) {
    if (event.source !== window.parent || event.origin !== location.origin ||
        event.data !== 'dnacalc-office-frame' || event.ports.length !== 1) { return; }
    window.removeEventListener('message', attach);
    port = event.ports[0];
    port.onmessage = function ({data}) {
      var request = pending.get(data.id);
      if (!request) { return; }
      pending.delete(data.id);
      if (data.error) { request.reject(new Error(data.error)); }
      else { request.resolve(data.reply); }
    };
    ready();
  }
  window.addEventListener('message', attach);
  window.__dnaOfficeTransport = async function (request) {
    await window.__dnaOfficeReady;
    return new Promise(function (resolve, reject) {
      var id = next++;
      pending.set(id, {resolve: resolve, reject: reject});
      port.postMessage({id: id, request: request});
    });
  };
})();
