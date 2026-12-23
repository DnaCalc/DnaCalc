/* The add-in's page receives a single port: the page that made it leaves it in __dnaOfficePort, or the local page
   posts it. */
(function () {
  'use strict';
  var next = 1, pending = new Map(), port, role;
  var dialogs = new Map(), parentHandlers = new Set();
  var ready;
  window.__dnaOfficeReady = new Promise(function (resolve) { ready = resolve; });

  function receive(event) {
    if (event.source !== window.parent || event.origin !== location.origin ||
        event.data?.type !== 'dnacalc-office-frame' || event.ports.length !== 1) { return; }
    window.removeEventListener('message', receive);
    attach(event.ports[0], event.data.role);
  }

  function attach(given, as) {
    port = given;
    role = as;
    port.onmessage = function ({data}) {
      if (data.dialog) { receiveDialog(data.dialog); return; }
      if (data.parentMessage) {
        parentHandlers.forEach(handler => handler(data.parentMessage));
        return;
      }
      if (data.command) {
        var {id, name} = data.command;
        var finished = false;
        var complete = function (error) {
          if (finished) { return; }
          finished = true;
          port.postMessage({completed: id, error: error?.message});
        };
        Promise.resolve().then(() => Office.actions._run(name, {
          completed: () => complete()
        })).catch(complete);
        return;
      }
      if (data.event) {
        window.__dnaOfficeReceiveEvent(data.event).catch(error => console.error(error));
        return;
      }
      var request = pending.get(data.id);
      if (!request) { return; }
      pending.delete(data.id);
      if (data.error) { request.reject(new Error(data.error)); }
      else { request.resolve(data.reply); }
    };
    ready();
    // A command may be called once the add-in's scripts have run.
    var tell = function () { port.postMessage({ready: true}); };
    if (document.readyState === 'complete') { tell(); }
    else { window.addEventListener('load', tell, {once: true}); }
  }
  if (window.__dnaOfficePort) { attach(window.__dnaOfficePort, 'office'); }
  else { window.addEventListener('message', receive); }
  window.__dnaOfficeTransport = async function (request) {
    await window.__dnaOfficeReady;
    if (role !== 'office') { throw new Error('Workbook requests are unavailable in dialogs'); }
    return new Promise(function (resolve, reject) {
      var id = next++;
      pending.set(id, {resolve: resolve, reject: reject});
      port.postMessage({id: id, request: request});
    });
  };

  window.__dnaOfficeDialog = async function (url, options, callback) {
    await window.__dnaOfficeReady;
    if (role !== 'office') {
      callback?.({status: 'failed', error: {code: 12007, message: 'A dialog cannot open another dialog'}});
      return;
    }
    var id = next++;
    dialogs.set(id, {callback: callback, handlers: new Map()});
    port.postMessage({openDialog: {id: id, url: String(url), width: options.width, height: options.height}});
  };

  window.__dnaOfficeMessageParent = function (message) {
    if (role !== 'dialog') { throw new Error('There is no parent dialog connection'); }
    port.postMessage({messageParent: message});
  };

  window.__dnaOfficeDialogParentHandler = function (handler, callback) {
    if (role === 'dialog') {
      parentHandlers.add(handler);
      callback?.({status: 'succeeded'});
    } else {
      callback?.({status: 'failed', error: {code: 12006, message: 'There is no parent dialog connection'}});
    }
  };

  function receiveDialog(data) {
    var state = dialogs.get(data.id);
    if (!state) { return; }
    if (data.status === 'failed') {
      dialogs.delete(data.id);
      state.callback?.({status: data.status, error: data.error});
    } else if (data.status === 'succeeded') {
      state.callback?.({status: data.status, value: {
        addEventHandler: function (type, handler) {
          if (!state.handlers.has(type)) { state.handlers.set(type, new Set()); }
          state.handlers.get(type).add(handler);
        },
        messageChild: function (message) {
          if (typeof message !== 'string') { throw new TypeError('Expected a string'); }
          port.postMessage({messageChild: {id: data.id, message: message}});
        },
        close: function () { port.postMessage({closeDialog: data.id}); }
      }});
    } else if (data.closed) {
      dialogs.delete(data.id);
      state.handlers.get(Office.EventType.DialogEventReceived)?.forEach(handler => handler({error: 12006}));
    } else if (typeof data.message === 'string') {
      state.handlers.get(Office.EventType.DialogMessageReceived)?.forEach(
        handler => handler({message: data.message, origin: data.origin})
      );
    }
  }
})();
