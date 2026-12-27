// What WebKit leaves to the program on a Mac: reading the clipboard without a question, and the paper that a page prints
// on. Runs in the program's own page, not in a frame of it, and `view.rs` answers.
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
