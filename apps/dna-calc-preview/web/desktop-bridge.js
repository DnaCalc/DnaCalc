// The desktop shell's one page-side piece: under WebView2 the page's "Worker" is the native
// workbook worker. The shell injects this before the page runs; it is transport only, a carrier
// for the same level-1 skin texts and tile bytes the browser worker exchanges. It holds no
// behaviour: the page, the protocol and the workbook are unchanged. `dnacalc serve` loads this same script with a
// data-dnacalc-socket attribute to select its loopback WebSocket carrier.
//
// Every message is a string; one with bytes is `text U+0001 base64(bytes)`, both ways. WebView2's shared
// buffers are not used: one can arrive after a string posted later, and the page then drops the update.
(function () {
  "use strict";
  var host = window.chrome && window.chrome.webview;
  var socketPath = document.currentScript && document.currentScript.getAttribute("data-dnacalc-socket");
  var socketCarrier = !host && socketPath;
  if (socketCarrier) {
    var address = new URL(socketPath, window.location.href);
    address.protocol = "ws:";
    var socket = new WebSocket(address.href);
    var waiting = [];
    socket.addEventListener("open", function () {
      waiting.forEach(function (message) { socket.send(message); });
      waiting = [];
    });
    host = {
      postMessage: function (message) {
        if (socket.readyState === WebSocket.CONNECTING) { waiting.push(message); }
        else if (socket.readyState === WebSocket.OPEN) { socket.send(message); }
        else { throw new Error("The native workbook connection is closed"); }
      },
      addEventListener: function (type, listener) { socket.addEventListener(type, listener); },
      removeEventListener: function (type, listener) { socket.removeEventListener(type, listener); }
    };
  }
  if (!host) { return; }
  // The program runs the workbook and answers `characters` beside the page. A plain web server does neither.
  window.__dnacalcNative = true;
  // The program on Linux says what it knows of the desktop (app/host_desktop.rs). The colors of the desktop's theme go on
  // the page's root, beneath the look of a skin or of a view, and off again when the person wants DNA Calc's own. The print
  // frame is paper.
  var hostDesktop = window === window.top ? window.__dnacalcHostDesktop : null;
  if (hostDesktop) {
    var FOLLOW = "dna-follow-desktop", wears = false;
    hostDesktop.follows = function () {
      try { return window.localStorage.getItem(FOLLOW) !== "off"; } catch (error) { return true; }
    };
    hostDesktop.follow = function (follows) {
      try { window.localStorage.setItem(FOLLOW, follows ? "on" : "off"); } catch (error) { /* For this window only. */ }
      hostDesktop.wear();
    };
    // A font that the theme brings with it. The page shows itself before it has read the font, and once more then.
    var font = null;
    function bring(wanted) {
      if (font && wanted && font.data === wanted.data) { return; }
      if (font) { document.fonts.delete(font.face); }
      font = null;
      if (!wanted) { return; }
      var mine = font = { data: wanted.data, face: new FontFace(wanted.family, decode(wanted.data).buffer) };
      mine.face.load().then(function () {
        if (font !== mine) { return; }
        document.fonts.add(mine.face);
        hostDesktop.letters = (hostDesktop.letters || 0) + 1;
        window.dispatchEvent(new Event("dnacalc-look"));
      }, function (why) { console.warn("The font of the desktop's theme: " + why); });
    }
    hostDesktop.wear = function () {
      var root = document.documentElement, look = hostDesktop.follows() ? hostDesktop.look : null;
      bring(look && look.font);
      if (look) {
        root.style.cssText = look.style;
        root.setAttribute("data-dna-theme", look.base);
        if (look.bar) { root.setAttribute("data-dna-theme-bar", look.bar); } else { root.removeAttribute("data-dna-theme-bar"); }
      } else if (wears) {
        root.style.cssText = "";
        root.removeAttribute("data-dna-theme");
        root.removeAttribute("data-dna-theme-bar");
      }
      wears = Boolean(look);
      window.dispatchEvent(new Event("dnacalc-look"));
    };
    if (hostDesktop.look) { hostDesktop.wear(); }
    // The keys with Super are the desktop's. One that it has no use for must not work as one with Ctrl here.
    ["keydown", "keyup"].forEach(function (type) {
      window.addEventListener(type, function (event) {
        if (event.metaKey && event.key !== "Meta") { event.stopImmediatePropagation(); }
      }, true);
    });
  }
  // The host may ask for print requests to be answered without the native print dialog (it blocks
  // the page until a person closes it). This script also runs in the print frame.
  if (window.__dnacalcNoPrintUi) {
    window.print = function () {};
  }
  var NativeWorker = window.Worker;
  var SEPARATOR = "\u0001";
  // Each Worker the page starts is a worker of its own, as in a browser. The first (the page's)
  // is channel 0 and its messages are unprefixed; a later one is channel N and its messages carry
  // `@N` and U+0002 in front, both ways.
  var CHANNEL_MARK = "\u0002";
  // The program's own file commands (Classic's Open, Save, Save As) travel apart from every Worker
  // channel, marked `desktop:` both ways.
  var DESKTOP_MARK = "desktop:";
  var channels = 0;
  var receivers = new Map();

  function channelOf(text) {
    var mark = text.charAt(0) === "@" ? text.indexOf(CHANNEL_MARK) : -1;
    return mark < 0 ? 0 : parseInt(text.slice(1, mark), 10);
  }

  function encode(bytes) {
    var text = "";
    for (var at = 0; at < bytes.length; at += 0x8000) {
      text += String.fromCharCode.apply(null, bytes.subarray(at, at + 0x8000));
    }
    return window.btoa(text);
  }

  function decode(text) {
    var binary = window.atob(text);
    var bytes = new Uint8Array(binary.length);
    for (var at = 0; at < binary.length; at += 1) { bytes[at] = binary.charCodeAt(at); }
    return bytes;
  }

  function DesktopWorker(url, options) {
    if (
      NativeWorker &&
      window.__dnaExtensionWorker &&
      String(url) === String(window.__dnaExtensionWorker)
    ) {
      return new NativeWorker(url, options);
    }
    var self = this;
    var channel = channels++;
    var prefix = channel === 0 ? "" : "@" + channel + CHANNEL_MARK;
    this._prefix = prefix;
    this._onmessage = null;
    this._onerror = null;
    this._listeners = [];
    this._receive = function (event) {
      var data = event.data;
      if (typeof data !== "string") { return; }
      if (!socketCarrier && data.startsWith(DESKTOP_MARK)) { return; }
      if (channelOf(data) !== channel) { return; }
      if (channel !== 0) { data = data.slice(data.indexOf(CHANNEL_MARK) + 1); }
      var split = data.indexOf(SEPARATOR);
      var message = split < 0 ? data : [data.slice(0, split), decode(data.slice(split + 1)).buffer];
      var delivered = { data: message };
      // The handler slot, as a browser's event dispatch reads it: a page script that wraps the
      // `onmessage` accessor (the smoke suite's latency page does) still sees every message.
      if (self._onmessage) { self._onmessage.call(self, delivered); }
      self._listeners.forEach(function (listener) { listener(delivered); });
    };
    this._channel = channel;
    receivers.set(channel, this._receive);
    host.addEventListener("message", this._receive);
    if (socketCarrier) {
      this._disconnected = function () {
        var event = new ErrorEvent("error", {
          message: "The native workbook connection closed; reload the page to reconnect",
          cancelable: true
        });
        if (self._onerror) { self._onerror.call(self, event); }
      };
      host.addEventListener("close", this._disconnected);
      host.addEventListener("error", this._disconnected);
    }
    // Every workbook worker is a level-1 skin channel: the native side opens its workbook now.
    host.postMessage(prefix + "hello:skin-v1");
  }
  // `onmessage` and `onerror` are accessors on the prototype, as on a browser Worker, so a subclass
  // may override them and reach this slot through `super`.
  ["onmessage", "onerror"].forEach(function (name) {
    Object.defineProperty(DesktopWorker.prototype, name, {
      configurable: true,
      enumerable: true,
      get: function () { return this["_" + name]; },
      set: function (handler) { this["_" + name] = typeof handler === "function" ? handler : null; }
    });
  });
  DesktopWorker.prototype.postMessage = function (data) {
    if (typeof data === "string") {
      host.postMessage(this._prefix + data);
    } else {
      host.postMessage(this._prefix + data[0] + SEPARATOR + encode(new Uint8Array(data[1])));
    }
  };
  DesktopWorker.prototype.addEventListener = function (type, listener) {
    if (type === "message") { this._listeners.push(listener); }
  };
  DesktopWorker.prototype.terminate = function () {
    receivers.delete(this._channel);
    host.removeEventListener("message", this._receive);
    // The window keeps its first workbook until it closes.
    if (!socketCarrier && this._channel !== 0) { host.postMessage(this._prefix + "bye"); }
    if (socketCarrier) {
      if (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING) {
        host.postMessage(this._prefix + "bye");
      }
      host.removeEventListener("close", this._disconnected);
      host.removeEventListener("error", this._disconnected);
    }
  };
  window.Worker = DesktopWorker;
  // VBA UserForms (userform.js) travel on their own `@form` mark, apart from every Worker channel, and so do the dialog
  // boxes of add-ins, whose messages begin with `dialog:` (dna_kit::addin_dialog).
  var FORM_MARK = "@form" + CHANNEL_MARK;
  window.__dnacalcFormCarrier = {
    send: function (text) { host.postMessage(FORM_MARK + text); },
    listen: function (receive) {
      host.addEventListener("message", function (event) {
        if (typeof event.data === "string" && event.data.startsWith(FORM_MARK)) {
          receive(event.data.slice(FORM_MARK.length));
        }
      });
    }
  };
  if (socketCarrier) {
    window.__dnacalcOfficeConnect = function (addin, onEvent) {
      var workbook = receivers.keys().next().value;
      if (workbook === undefined) { throw new Error("Open a workbook before opening an add-in"); }
      var channel = channels++;
      var prefix = "@" + channel + CHANNEL_MARK;
      var pending = new Map(), connected = false, closed = false;
      var open, refuse;
      var ready = new Promise(function (resolve, reject) { open = resolve; refuse = reject; });

      function stop(message) {
        if (closed) { return; }
        closed = true;
        host.removeEventListener("message", receive);
        host.removeEventListener("close", disconnect);
        host.removeEventListener("error", disconnect);
        if (!connected) { refuse(new Error(message)); }
        pending.forEach(function (request) {
          request.reject(new Error(message + "; the outcome is unknown"));
        });
        pending.clear();
      }

      function disconnect() { stop("The native Office connection closed"); }

      function receive(event) {
        if (typeof event.data !== "string" || !event.data.startsWith(prefix)) { return; }
        var text = event.data.slice(prefix.length);
        var reply = JSON.parse(text);
        if (!connected) {
          if (reply.OfficeOpened === true) { connected = true; open(); }
          else { stop(reply.Failed?.message || "The host refused the Office connection"); }
        } else if (reply.Event) {
          onEvent(reply.Event);
        } else {
          var id = reply.Reply?.id ?? reply.Failed?.id;
          var request = pending.get(id);
          if (request) { pending.delete(id); request.resolve(text); }
          else if (reply.Failed) { stop(reply.Failed.message); }
        }
      }

      host.addEventListener("message", receive);
      host.addEventListener("close", disconnect);
      host.addEventListener("error", disconnect);
      try {
        host.postMessage(prefix + "hello:office:" + JSON.stringify({ workbook: workbook, addin: addin }));
      } catch (error) { stop(error.message); }
      return {
        ready: ready,
        request: function (text) {
          return new Promise(function (resolve, reject) {
            if (!connected || closed) { return reject(new Error("The Office connection is unavailable")); }
            var id = JSON.parse(text).id;
            if (!Number.isSafeInteger(id) || pending.has(id)) { return reject(new Error("Invalid Office request id")); }
            pending.set(id, { resolve: resolve, reject: reject });
            try { host.postMessage(prefix + text); }
            catch (error) { stop(error.message); }
          });
        },
        close: function () {
          if (closed) { return; }
          try { host.postMessage(prefix + "bye"); } finally { disconnect(); }
        }
      };
    };
  }
  // The desktop marker selects native file dialogs in the page. The socket route uses the
  // browser's file input and downloads, even though its workbook worker is native.
  if (!socketCarrier) {
    window.__dnacalcDesktop = {
      native: NativeWorker !== undefined,
      // Asks the program to run one of its file commands (`file.open`, `file.save`, `file.save-as`).
      command: function (name) { host.postMessage(DESKTOP_MARK + name); }
    };
    // `desktop:opened:NAME`, U+0001 and the bytes: the file whose workbook this window began with, for the journal.
    // The workbook the person chose in the program's Open dialog: `desktop:open:NAME`, U+0001 and its
    // bytes. The page opens it as it opens a file it read itself.
    var OPEN_MARK = DESKTOP_MARK + "open:";
    var OPENED_MARK = DESKTOP_MARK + "opened:";
    // `desktop:kept:[NAME, STAMP]` and the bytes: a copy of the workbook with what macros changed, for the journal.
    var KEPT_MARK = DESKTOP_MARK + "kept:";
    var CLOSE_MARK = DESKTOP_MARK + "close:";
    var LOOK_MARK = DESKTOP_MARK + "look:";
    var UPDATE_MARK = DESKTOP_MARK + "update:";
    // What the program did about the workbook's macros in a code editor (dna_kit::macro_editor::hear, as JSON).
    var MACROS_MARK = DESKTOP_MARK + "macros:";
    // The editors that are here and what the person chose (dna_kit::workshop::hear, as JSON).
    var WORKSHOP_MARK = DESKTOP_MARK + "workshop:";
    // An add-in's command can ask whether the person pressed Escape (xlAbort). The program hears of it from here where it
    // doesn't see the page's keys itself.
    window.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && !event.repeat) { host.postMessage(DESKTOP_MARK + "escape"); }
    }, true);
    // A command of the page that the person chose in the program's own menu bar (a Mac's File menu).
    var RUN_MARK = DESKTOP_MARK + "run:";
    host.addEventListener("message", function (event) {
      var data = event.data;
      if (typeof data !== "string") { return; }
      if (data.startsWith(CLOSE_MARK)) {
        window.dispatchEvent(new CustomEvent("dnacalc-desktop-close", { detail: data.slice(CLOSE_MARK.length) }));
        return;
      }
      // What the program knows of a newer version of itself (dna-shell, workbook/update.rs).
      if (data.startsWith(UPDATE_MARK)) {
        window.__dnacalcUpdate = data.slice(UPDATE_MARK.length);
        window.dispatchEvent(new Event("dnacalc-update"));
        return;
      }
      if (data.startsWith(MACROS_MARK)) {
        window.dispatchEvent(new CustomEvent("dnacalc-desktop-macros", { detail: data.slice(MACROS_MARK.length) }));
        return;
      }
      if (data.startsWith(WORKSHOP_MARK)) {
        window.dispatchEvent(new CustomEvent("dnacalc-desktop-workshop", { detail: data.slice(WORKSHOP_MARK.length) }));
        return;
      }
      if (data.startsWith(RUN_MARK)) {
        window.dispatchEvent(new CustomEvent("dnacalc-desktop-run", { detail: data.slice(RUN_MARK.length) }));
        return;
      }
      if (hostDesktop && data.startsWith(LOOK_MARK)) {
        hostDesktop.look = JSON.parse(data.slice(LOOK_MARK.length));
        hostDesktop.wear();
        return;
      }
      var events = {};
      events[OPEN_MARK] = "dnacalc-desktop-open";
      events[OPENED_MARK] = "dnacalc-desktop-opened";
      events[KEPT_MARK] = "dnacalc-desktop-kept";
      var mark = Object.keys(events).find(function (mark) { return data.startsWith(mark); });
      if (!mark) { return; }
      var split = data.indexOf(SEPARATOR);
      if (split < 0) { return; }
      window.dispatchEvent(new CustomEvent(events[mark], {
        detail: { name: data.slice(mark.length, split), bytes: decode(data.slice(split + 1)) }
      }));
    });
  }
})();
