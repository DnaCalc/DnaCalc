// What WebKit leaves to the program on a Mac: reading the clipboard without a question, the Edit menu, and the paper that a
// page prints on. Runs in the program's own page, not in a frame of it, and `view.rs` answers.
(function () {
  "use strict";
  var ipc = window.ipc;
  var asked = 0;
  var waiting = new Map();
  Object.defineProperty(window, "__dnacalcClipboard", {
    value: function (number, held) {
      var answer = waiting.get(number);
      waiting.delete(number);
      if (answer) { answer(held); }
    }
  });
  function held() {
    return new Promise(function (answer) {
      asked += 1;
      waiting.set(asked, answer);
      ipc.postMessage("mac:clipboard " + asked);
    });
  }
  if (navigator.clipboard) {
    Object.defineProperty(navigator.clipboard, "read", {
      value: function () {
        return held().then(function (found) {
          var kinds = {};
          if (found.html) { kinds["text/html"] = new Blob([found.html], { type: "text/html" }); }
          if (found.text) { kinds["text/plain"] = new Blob([found.text], { type: "text/plain" }); }
          return Object.keys(kinds).length ? [new ClipboardItem(kinds)] : [];
        });
      }
    });
    Object.defineProperty(navigator.clipboard, "readText", {
      value: function () { return held().then(function (found) { return found.text; }); }
    });
  }

  // An item of the Edit menu does what its key does: the page has the key first, and WebKit when the page leaves it.
  // `shell.rs` asks here and acts for WebKit when the answer is false. That a key press the page left comes here too is known
  // by `left`.
  var left = "";
  window.addEventListener("keydown", function (event) {
    if (!event.isTrusted || !event.metaKey) { return; }
    var key = event.key.toLowerCase();
    left = key;
    setTimeout(function () { if (event.defaultPrevented && left === key) { left = ""; } }, 0);
    setTimeout(function () { if (left === key) { left = ""; } }, 500);
  }, true);
  Object.defineProperty(window, "__dnacalcEdit", {
    value: function (key) {
      var pressed = left === key;
      left = "";
      var at = document.activeElement || document.body;
      while (at.shadowRoot && at.shadowRoot.activeElement) { at = at.shadowRoot.activeElement; }
      if (pressed || at.tagName === "IFRAME") { return false; }
      return !at.dispatchEvent(new KeyboardEvent("keydown", {
        key: key, code: "Key" + key.toUpperCase(), metaKey: true, bubbles: true, cancelable: true, composed: true
      }));
    }
  });

  // WebKit prints on the paper of the print job and does not read the size in `@page`.
  function paper() {
    var size = "";
    Array.from(document.styleSheets).forEach(function (sheet) {
      var rules;
      try { rules = sheet.cssRules; } catch (_) { return; }
      Array.from(rules).forEach(function (rule) {
        if (!(rule instanceof CSSPageRule) || rule.selectorText) { return; }
        var found = /size:\s*([\d.]+)px\s+([\d.]+)px/.exec(rule.cssText);
        if (found) { size = found[1] + " " + found[2]; }
      });
    });
    return size;
  }
  var print = window.print;
  window.print = function () {
    ipc.postMessage("mac:paper " + paper());
    print.call(window);
  };
})();
