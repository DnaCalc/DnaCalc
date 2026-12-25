/* The local page owns the workbook socket and hosts each add-in in a sandboxed frame. */
(function () {
  'use strict';
  var {src} = document.currentScript;
  var inventory = fetch(new URL('office-addins.json', src)).then(function (response) {
    if (!response.ok) { throw new Error('Could not read the Office add-ins'); }
    return response.json();
  });
  var active, nextAction = 1;

  function report(error) {
    var status = document.querySelector('[data-dnacalc="addin-status"]');
    if (status) { status.textContent = error.message; }
  }

  function sandbox(addin, url, role, receive, navigated) {
    var frame = document.createElement('iframe');
    frame.title = addin.name;
    frame.setAttribute('sandbox', 'allow-scripts allow-forms');
    frame.referrerPolicy = 'no-referrer';
    var channel = new MessageChannel();
    var started, disconnected;
    var ready = new Promise(function (resolve, reject) { started = resolve; disconnected = reject; });
    var timer = setTimeout(function () { disconnected(new Error('The Office frame did not start')); }, 15000);
    channel.port1.onmessage = function ({data}) {
      if (data?.ready === true) { clearTimeout(timer); started(); }
      else if (data) { receive(data); }
    };
    frame.addEventListener('load', function () {
      frame.contentWindow.postMessage({type: 'dnacalc-office-frame', role: role}, '*', [channel.port2]);
      frame.addEventListener('load', navigated, {once: true});
    }, {once: true});
    frame.src = url;
    return {
      frame: frame, port: channel.port1, ready: ready,
      close: function () {
        clearTimeout(timer);
        disconnected(new Error('The Office frame closed'));
        channel.port1.close();
        frame.remove();
      }
    };
  }

  function show(addin, runtime) {
    var panel = document.createElement('aside');
    panel.className = 'dc-office-pane';
    panel.setAttribute('aria-label', addin.name);
    var grid = document.querySelector('[data-dnacalc="grid"][data-grid-active="true"]');
    if (grid) { panel.style.top = Math.max(0, grid.getBoundingClientRect().top) + 'px'; }
    var header = document.createElement('header');
    var label = document.createElement('strong');
    label.textContent = addin.name;
    var button = document.createElement('button');
    button.type = 'button';
    button.textContent = 'Close';
    button.addEventListener('click', runtime.close);
    header.append(label, button);
    panel.append(header, runtime.frame);
    document.body.append(panel);
    return panel;
  }

  async function launch(addin, url, visible) {
    var runtime, panel, dialog, actions = new Map(), closed = false;
    var connection = window.__dnacalcOfficeConnect(addin.id, function (event) {
      if (runtime) { runtime.port.postMessage({event: event}); }
    });
    await connection.ready;
    var surface = sandbox(addin, url, 'office', receive, close);
    function close() {
      if (closed) { return; }
      closed = true;
      actions.forEach(action => action.reject(new Error('The Office frame closed')));
      dialog?.close(false);
      surface.close();
      connection.close();
      panel?.remove();
      if (active === runtime) { active = null; }
    }

    async function openDialog(request) {
      if (!Number.isSafeInteger(request.id) || typeof request.url !== 'string') { return; }
      function fail(code, message) {
        surface.port.postMessage({dialog: {id: request.id, status: 'failed', error: {code: code, message: message}}});
      }
      if (dialog) { fail(12007, 'This add-in already has an open dialog'); return; }
      var source;
      try { source = new URL(request.url, new URL(url, location.origin)); }
      catch (_) { fail(12002, 'The dialog URL is invalid'); return; }
      if (source.origin !== location.origin || !source.pathname.startsWith(addin.base) ||
          !source.pathname.toLowerCase().endsWith('.html')) {
        fail(12004, 'The dialog needs an HTML page in this add-in');
        return;
      }
      var box = document.createElement('dialog');
      box.className = 'dc-office-dialog';
      box.setAttribute('aria-label', addin.name);
      if (Number.isFinite(request.width)) {
        box.style.width = Math.min(95, Math.max(10, request.width)) + 'vw';
      }
      if (Number.isFinite(request.height)) {
        box.style.height = Math.min(95, Math.max(10, request.height)) + 'vh';
      }
      var button = document.createElement('button');
      button.type = 'button';
      button.textContent = 'Close';
      var child = sandbox(addin, source.href, 'dialog', function (message) {
        if (typeof message.messageParent === 'string') {
          surface.port.postMessage({dialog: {id: request.id, message: message.messageParent, origin: source.origin}});
        }
      }, function () { end(true); });
      var opened = false;
      function end(notify) {
        if (dialog?.id !== request.id) { return; }
        dialog = null;
        child.close();
        box.remove();
        if (notify && opened) { surface.port.postMessage({dialog: {id: request.id, closed: true}}); }
      }
      dialog = {id: request.id, port: child.port, close: end};
      button.addEventListener('click', function () { end(true); });
      box.addEventListener('cancel', function (event) { event.preventDefault(); end(true); });
      box.append(button, child.frame);
      document.body.append(box);
      box.showModal();
      try {
        await child.ready;
        opened = true;
        surface.port.postMessage({dialog: {id: request.id, status: 'succeeded'}});
      } catch (error) {
        end(false);
        fail(12002, error.message);
      }
    }

    async function receive(data) {
      if (data.openDialog) { await openDialog(data.openDialog); return; }
      if (dialog && data.closeDialog === dialog.id) { dialog.close(true); return; }
      if (dialog && data.messageChild?.id === dialog.id && typeof data.messageChild.message === 'string') {
        dialog.port.postMessage({parentMessage: {message: data.messageChild.message, origin: location.origin}});
        return;
      }
      if (data.completed) {
        var action = actions.get(data.completed);
        if (action) {
          actions.delete(data.completed);
          if (data.error) { action.reject(new Error(data.error)); }
          else { action.resolve(); }
        }
        return;
      }
      if (!Number.isSafeInteger(data.id) || typeof data.request !== 'string') { return; }
      try {
        var message = JSON.parse(data.request);
        var request = message.request || {};
        if (!request.AutomationBatch && !request.AutomationRelease) { throw new Error('Unknown Office request'); }
        var reply = await connection.request(JSON.stringify({id: message.id, request: request}));
        surface.port.postMessage({id: data.id, reply: reply});
      } catch (error) {
        surface.port.postMessage({id: data.id, error: error.message});
      }
    }
    runtime = {
      id: addin.id, url: url, frame: surface.frame, port: surface.port, close: close,
      run: function (name) {
        var id = nextAction++;
        return new Promise(function (resolve, reject) {
          var timer = setTimeout(function () {
            actions.delete(id);
            reject(new Error('The Office command did not complete'));
          }, 15000);
          actions.set(id, {
            resolve: function () { clearTimeout(timer); resolve(); },
            reject: function (error) { clearTimeout(timer); reject(error); }
          });
          surface.port.postMessage({command: {id: id, name: name}});
        });
      }
    };
    if (visible) {
      active?.close();
      active = runtime;
      panel = show(addin, runtime);
    } else {
      surface.frame.hidden = true;
      document.body.append(surface.frame);
    }
    try { await surface.ready; } catch (error) { close(); throw error; }
    return runtime;
  }

  async function runCommand(addin, command) {
    if (!command.function) { await launch(addin, command.page, true); return; }
    var pane = active?.id === addin.id && active.url === command.page ? active : null;
    var runtime = pane || await launch(addin, command.page, false);
    try { await runtime.run(command.function); }
    finally { if (!pane) { runtime.close(); } }
  }

  function commands(addins) {
    var group = document.createElement('div');
    group.className = 'dc-office-commands';
    group.setAttribute('role', 'group');
    group.setAttribute('aria-label', 'Office add-in commands');
    for (var addin of addins) {
      for (var command of addin.commands) {
        let owner = addin, action = command;
        let button = document.createElement('button');
        button.type = 'button';
        button.textContent = command.label;
        button.dataset.dnacalc = 'addin-ribbon-command';
        button.addEventListener('click', async function () {
          button.disabled = true;
          try { await runCommand(owner, action); } catch (error) { report(error); }
          finally { button.disabled = false; }
        });
        group.append(button);
      }
    }
    if (!group.childElementCount) { return; }
    var observer = new MutationObserver(place);
    function place() {
      var menu = document.querySelector('[data-dnacalc="addin-menu"]');
      if (menu) { menu.after(group); observer.disconnect(); }
    }
    observer.observe(document.documentElement, {subtree: true, childList: true});
    place();
  }

  inventory.then(commands).catch(report);
  window.__dnacalcOpenOfficePane = function (path) {
    inventory.then(function (entries) {
      var addin = entries.find(function (entry) { return entry.path === path; });
      if (!addin?.pane) { throw new Error('This add-in has no task pane'); }
      var menu = document.querySelector('[data-dnacalc="addin-menu"]');
      if (menu) { menu.open = false; }
      return launch(addin, addin.pane, true);
    }).catch(report);
  };
})();
