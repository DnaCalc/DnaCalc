/* The local page owns the workbook socket and hosts each add-in in a sandboxed frame. */
(function () {
  'use strict';
  var {src} = document.currentScript;
  var inventory = fetch(new URL('office-addins.json', src)).then(function (response) {
    if (!response.ok) { throw new Error('Could not read the Office add-ins'); }
    return response.json();
  });
  var active;

  function close() {
    if (!active) { return; }
    active.port.close();
    active.connection.close();
    active.panel.remove();
    active = null;
  }

  function mount(addin, connection) {
    close();
    var panel = document.createElement('aside');
    panel.className = 'dc-office-pane';
    panel.setAttribute('aria-label', addin.name);
    var header = document.createElement('header');
    var label = document.createElement('strong');
    label.textContent = addin.name;
    var button = document.createElement('button');
    button.type = 'button';
    button.textContent = 'Close';
    button.addEventListener('click', close);
    header.append(label, button);
    var frame = document.createElement('iframe');
    frame.title = addin.name;
    frame.setAttribute('sandbox', 'allow-scripts');
    frame.referrerPolicy = 'no-referrer';
    var channel = new MessageChannel();
    channel.port1.onmessage = async function ({data}) {
      if (!data || !Number.isSafeInteger(data.id) || typeof data.request !== 'string') { return; }
      try {
        var message = JSON.parse(data.request);
        var request = message.request || {};
        if (!request.AutomationBatch && !request.AutomationRelease) { throw new Error('Unknown Office request'); }
        var reply = await connection.request(JSON.stringify({id: message.id, request: request}));
        channel.port1.postMessage({id: data.id, reply: reply});
      } catch (error) {
        channel.port1.postMessage({id: data.id, error: error.message});
      }
    };
    frame.addEventListener('load', function () {
      frame.contentWindow.postMessage('dnacalc-office-frame', '*', [channel.port2]);
      frame.addEventListener('load', function () {
        if (active?.panel === panel) { close(); }
      }, {once: true});
    }, {once: true});
    frame.src = addin.pane;
    panel.append(header, frame);
    active = {panel: panel, connection: connection, port: channel.port1};
    document.body.append(panel);
  }

  async function open(path) {
    var addin = (await inventory).find(function (entry) { return entry.path === path; });
    if (!addin) { throw new Error('This add-in has no task pane'); }
    var connection = window.__dnacalcOfficeConnect(addin.id, function (event) {
      if (active?.connection === connection) { active.port.postMessage({event: event}); }
    });
    await connection.ready;
    mount(addin, connection);
  }
  window.__dnacalcOpenOfficePane = function (path) {
    open(path).catch(function (error) {
      var status = document.querySelector('[data-dnacalc="addin-status"]');
      if (status) { status.textContent = error.message; }
    });
  };
})();
