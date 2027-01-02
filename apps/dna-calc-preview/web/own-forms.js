// DNA Calc's own forms in the page (apps/dna-forms). CalcForms draws the form, which arrives as a list of
// drawing steps for a canvas (calcforms.js). Over the canvas stands one unseen native element for each
// control, for screen readers, input methods and tests. It holds no behaviour: the mouse and the keys go to
// the runtime, and the element follows what the runtime says. Positions are in points.
(function () {
  "use strict";
  var ZOOM = 96 / 72, MOVE_EVERY = 50;
  var nextGroup = 0;

  function style(node, styles) { Object.keys(styles).forEach(function (key) { node.style[key] = styles[key]; }); }
  function mark(node, name, value) {
    if (value === null || value === undefined || value === false) { node.removeAttribute(name); }
    else if (node.getAttribute(name) !== String(value)) { node.setAttribute(name, value); }
  }
  function words(node, text) { if (node.textContent !== text) { node.textContent = text; } }
  function box(node, x, y, w, h) {
    // A page has its own least sizes for buttons.
    style(node, { left: x * ZOOM + "px", top: y * ZOOM + "px", width: w * ZOOM + "px", height: h * ZOOM + "px", minWidth: "0", minHeight: "0" });
  }
  // AltGr types a character: it is not Ctrl and Alt, as which Windows reports it.
  function typing(event) { return Boolean(event.getModifierState && event.getModifierState("AltGraph")); }
  function shift(event) {
    var chord = !typing(event);
    return (event.shiftKey ? 1 : 0) + (chord && (event.ctrlKey || event.metaKey) ? 2 : 0) + (chord && event.altKey ? 4 : 0);
  }

  // The page's colors, in the order of dna-forms' `Look`.
  var TOKENS = ["bg", "paper", "ink", "ink-2", "line", "accent", "paper", "paper", "line"];
  function look(client) {
    var styles = getComputedStyle(client), probe = document.createElement("canvas").getContext("2d");
    // The edges that the desktop's theme gives its controls, unless a skin or a view has colors of its own here. A raised
    // button has the color of its ground.
    var root = getComputedStyle(document.documentElement);
    var edges = styles.getPropertyValue("--dna-paper") === root.getPropertyValue("--dna-paper") ? root.getPropertyValue("--dna-edges").trim() : "";
    var tokens = TOKENS.slice();
    if (edges) { tokens[7] = "bg"; }
    return tokens.map(function (token) {
      var color = styles.getPropertyValue("--dna-" + token).trim();
      if (!color) { return -1; }
      probe.fillStyle = "#000000";
      probe.fillStyle = color;
      return /^#[0-9a-f]{6}$/.test(probe.fillStyle) ? parseInt(probe.fillStyle.slice(1), 16) : -1;
    }).concat([parseFloat(root.getPropertyValue("--dna-radius-chip"))], edges ? edges.split(/\s+/).map(Number) : []);
  }

  // The person turned the system's light or dark setting. A skin or a view with its own look says so itself.
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", function () { window.dispatchEvent(new Event("dnacalc-look")); });

  // `quiet`: only a field takes the focus on a click, and the keys at the other controls are the owner's.
  function open(client, canvas, layer, receive, quiet, beside) {
    // After `close` nobody listens, but a timer or the end of a click can still come.
    function send(message) { if (receive) { receive(message); } }
    var shown = new Map(), order = "", focused = "", placing = false, composing = false, latest = [];
    var group = "dna-form-" + (nextGroup += 1);

    // A control that cannot hold the page's focus leaves it to the form, so that the keys go on reaching it.
    function target() {
      var entry = shown.get(focused);
      return entry && entry.control.shown && entry.control.enabled ? entry.node : layer;
    }
    // Hidden or disabled: the browser takes the focus away a little later.
    function loses(element) { return element.disabled || getComputedStyle(element).visibility === "hidden"; }
    function focus() {
      placing = true;
      target().focus({ preventScroll: true });
      placing = false;
    }

    function element(control) {
      switch (control.kind) {
        case "text": return document.createElement(control.lines ? "textarea" : "input");
        case "slider": case "check": case "choice": case "combo": return document.createElement("input");
        case "button": case "toggle": case "ribbon": return document.createElement("button");
        case "list": case "drop": case "palette": return document.createElement("select");
        default: return document.createElement("div");
      }
    }

    function make(control) {
      var node = element(control), kind = control.kind;
      var writes = kind === "text" || kind === "combo";
      node.tabIndex = -1;
      node.setAttribute("data-control", control.name);
      if (kind !== "group" && kind !== "ribbon-group" && kind !== "sheets") { node.style.opacity = "0"; }
      if (kind === "ribbon-group") { node.setAttribute("role", "group"); node.style.pointerEvents = "none"; }
      if (kind === "group") { node.className = "dna-form-group"; node.setAttribute("role", "group"); node.style.pointerEvents = "none"; }
      if (kind === "text" && !control.lines) { node.type = control.secret ? "password" : "text"; }
      if (kind === "check") { node.type = "checkbox"; }
      if (kind === "choice") { node.type = "radio"; node.name = group + control.group; }
      if (kind === "button" || kind === "toggle" || kind === "ribbon") { node.type = "button"; }
      if (kind === "list") { node.multiple = control.many; node.size = 4; }
      if (kind === "combo") { node.setAttribute("role", "combobox"); node.setAttribute("aria-expanded", "false"); }
      if (kind === "tabs") { node.setAttribute("role", "tablist"); }
      if (kind === "menu" || kind === "gallery" || kind === "tree") {
        node.setAttribute("role", kind === "tree" ? "tree" : "menu");
        node.style.overflow = "hidden";
        // The runtime scrolls the rows, and places the elements anew.
        node.addEventListener("scroll", function () { node.scrollTop = 0; });
      }
      if (kind === "spin") { node.setAttribute("role", "presentation"); }
      if (kind === "slider") {
        node.type = "range";
        node.step = "any";
        // A test, or a reader's own way: the runtime gets the mouse and the keys.
        node.addEventListener("change", function () { send("set\t" + control.name + "\t" + node.value); });
      }
      if (kind === "sheets") {
        style(node, { overflow: "hidden", background: "none" });
        node.addEventListener("scroll", function () { node.scrollLeft = 0; });
      }
      if (writes) { node.autocomplete = "off"; node.spellcheck = false; }
      node.addEventListener("focus", function () {
        if (!placing && control.name !== focused && kind !== "group" && kind !== "ribbon-group" && kind !== "label") { send("enter\t" + control.name); }
      });
      // A test, or a reader's own way to choose: the native element changed by itself.
      if (kind === "list" || kind === "drop" || kind === "palette") {
        node.addEventListener("change", function () {
          send("set\t" + control.name + "\t" + Array.from(node.selectedOptions).map(function (row) { return row.index; }).join());
        });
      }
      return { node: node, writes: writes, control: control };
    }

    function parts(node, count, tag) {
      while (node.children.length > count) { node.lastChild.remove(); }
      while (node.children.length < count) { node.appendChild(document.createElement(tag)); }
      return Array.from(node.children);
    }

    // The owner's attributes, without those of last time that it no longer names.
    function attributes(node, pairs, before) {
      var names = pairs.map(function (pair) { return pair[0]; });
      (before || []).forEach(function (name) { if (names.indexOf(name) < 0) { node.removeAttribute(name); } });
      pairs.forEach(function (pair) { mark(node, pair[0], pair[1]); });
      return names;
    }

    // The arrow of a split button, or the button at the end of a box for cells, is a button of its own, over the first one.
    function arrow(entry, control) {
      if (!control.split && entry.arrow) { entry.arrow.remove(); entry.arrow = null; }
      if (!control.split) { return; }
      if (!entry.arrow) {
        entry.arrow = document.createElement("button");
        entry.arrow.type = "button";
        entry.arrow.tabIndex = -1;
        entry.arrow.style.opacity = "0";
      }
      var below = control.split === "below", x = control.place[0], y = control.place[1], w = control.place[2], h = control.place[3];
      var wide = control.split === "end" ? 14.5 : 11.25;
      if (below) { box(entry.arrow, x, y + 29, w, h - 29); } else { box(entry.arrow, x + w - wide, y, wide, h); }
      if (control.split === "end") { entry.arrow.disabled = !control.enabled; }
      entry.arrow.style.visibility = entry.node.style.visibility;
      entry.arrowMarks = attributes(entry.arrow, control.arrowMarks, entry.arrowMarks);
      if (entry.arrow.previousSibling !== entry.node && entry.node.parentNode) { entry.node.after(entry.arrow); }
    }

    function tell(entry, control) {
      var node = entry.node, kind = control.kind;
      entry.control = control;
      box(node, control.place[0], control.place[1], control.place[2], control.place[3]);
      node.style.visibility = control.shown ? "" : "hidden";
      entry.marks = attributes(node, control.marks, entry.marks);
      if (kind === "ribbon") {
        mark(node, "aria-disabled", control.enabled ? "false" : "true");
        arrow(entry, control);
      } else if ("disabled" in node) { node.disabled = !control.enabled; }
      else { mark(node, "aria-disabled", control.enabled ? null : "true"); }
      if (kind === "label") { words(node, control.caption); return; }
      if (kind === "button" || kind === "toggle" || kind === "ribbon") { words(node, control.caption); }
      else if (kind !== "spin" && kind !== "menu" && kind !== "gallery") { mark(node, "aria-label", control.label || null); }
      if (kind === "text") { arrow(entry, control); }
      mark(node, "title", control.tip || null);
      if (kind === "check") {
        node.checked = control.value === true;
        node.indeterminate = control.value === null || control.value === undefined;
      } else if (kind === "choice") {
        node.checked = control.value === true;
      } else if (kind === "toggle") {
        mark(node, "aria-pressed", control.value === true ? "true" : "false");

      } else if (kind === "list" || kind === "drop" || kind === "palette") {
        parts(node, (control.rows || []).length, "option").forEach(function (option, at) {
          var row = control.rows[at];
          mark(option, "value", row[0]);
          words(option, row[1]);
          option.told = attributes(option, (control.rowMarks || [])[at] || [], option.told);
          var chosen = (control.value || []).indexOf(at) >= 0;
          if (option.selected !== chosen) { option.selected = chosen; }
          // Each row's element lies over its painted row.
          if (kind === "list") { style(option, { boxSizing: "border-box", height: control.rowHeight * ZOOM + "px", minHeight: "0", padding: "0", margin: "0", font: "10px/1 sans-serif", overflow: "hidden" }); }
        });
        if (kind === "list") {
          style(node, { boxSizing: "border-box", border: "0", padding: "2px 0" });
          node.scrollTop = control.firstRow * control.rowHeight * ZOOM;
        }
        if (!(control.value || []).length && node.selectedIndex >= 0) { node.selectedIndex = -1; }
      } else if (kind === "tabs") {
        var left = 1.5;
        parts(node, (control.rows || []).length, "button").forEach(function (tab, at) {
          var on = (control.value || []).indexOf(at) >= 0;
          tab.type = "button";
          tab.tabIndex = -1;
          tab.style.position = "absolute";
          box(tab, left, 0, control.widths[at], control.place[3]);
          left += control.widths[at];
          mark(tab, "role", "tab");
          mark(tab, "value", control.rows[at][0]);
          mark(tab, "aria-selected", on ? "true" : "false");
          words(tab, control.rows[at][1]);
        });
      } else if (kind === "menu" || kind === "gallery" || kind === "tree") {
        menu(node, control);
      } else if (kind === "sheets") {
        sheets(node, control);
      } else if (kind === "slider") {
        node.min = control.least;
        node.max = control.most;
        if (Number(node.value) !== control.value) { node.value = control.value; }
      } else if (kind === "spin") {
        parts(node, 2, "button").forEach(function (arrow, at) {
          arrow.type = "button";
          arrow.tabIndex = -1;
          arrow.style.position = "absolute";
          box(arrow, 0, at * control.place[3] / 2, control.place[2], control.place[3] / 2);
          mark(arrow, "data-step", at ? "down" : "up");
          mark(arrow, "aria-label", at ? "Down" : "Up");
        });
      } else if (entry.writes) {
        write(entry);
      }
    }

    // The tabs of the sheets. What a click on one does is the owner's, which listens to these elements.
    function sheets(node, control) {
      parts(node, control.menu.length, "button").forEach(function (tab, at) {
        var now = control.menu[at];
        tab.type = "button";
        style(tab, { position: "absolute", border: "0", padding: "0", background: "none", color: "transparent" });
        box(tab, now.place[0], now.place[1], now.place[2], now.place[3]);
        tab.disabled = !now.enabled;
        tab.hidden = now.vacant;
        // The keys can come to a tab that is scrolled away.
        tab.onfocus = function () { if (now.at !== undefined) { send("mark\t" + control.name + "\t" + now.at); } };
        words(tab, now.caption);
        while (tab.children.length < now.notes.length) { tab.appendChild(document.createElement("span")); }
        while (tab.children.length > now.notes.length) { tab.lastElementChild.remove(); }
        now.notes.forEach(function (marks, which) { tab.children[which].told = attributes(tab.children[which], marks, tab.children[which].told); });
        tab.told = attributes(tab, now.marks, tab.told);
      });
    }

    function menu(node, control) {
      var marked = null;
      parts(node, control.menu.length, "button").forEach(function (row, at) {
        var now = control.menu[at], item = now.kind === "item", branch = now.kind === "row";
        var id = group + "-" + control.name + "-" + now.at;
        row.type = "button";
        row.tabIndex = -1;
        row.at = now.at;
        row.onfocus = function () { send("mark\t" + control.name + "\t" + now.at); };
        // The mark goes along when the keys go to a menu's other part.
        row.onblur = function (event) { if (!branch && event.relatedTarget && layer.contains(event.relatedTarget) && !node.contains(event.relatedTarget)) { send("mark\t" + control.name + "\t-1"); } };
        row.style.position = "absolute";
        box(row, now.place[0], now.place[1], now.place[2], now.place[3]);
        // The rows of the last menu may have left theirs.
        Array.from(row.attributes).forEach(function (old) {
          if (/^(data-|disabled$|value$|title$|aria-)/.test(old.name) && !(now.marks || []).some(function (pair) { return pair[0] === old.name; })) { row.removeAttribute(old.name); }
        });
        mark(row, "id", id);
        mark(row, "role", branch ? "treeitem" : item ? now.checked ? "menuitemcheckbox" : "menuitem" : now.kind === "line" ? "separator" : "presentation");
        mark(row, "aria-checked", branch && now.checks ? now.checked === null ? "mixed" : String(now.checked) : item && now.checked ? "true" : null);
        mark(row, "aria-disabled", (item || branch) && !now.enabled ? "true" : null);
        mark(row, "aria-level", branch ? now.level : null);
        mark(row, "aria-posinset", branch ? now.number : null);
        mark(row, "aria-setsize", branch ? control.count : null);
        mark(row, "aria-selected", branch ? String(now.marked) : null);
        mark(row, "aria-haspopup", item && now.submenu !== null ? "menu" : null);
        mark(row, "aria-expanded", item && now.submenu !== null ? String(now.submenu) : branch && now.open !== null ? String(now.open) : null);
        mark(row, "aria-keyshortcuts", now.shortcut || null);
        (now.marks || []).forEach(function (pair) { mark(row, pair[0], pair[1]); });
        words(row, (now.caption || "") + (now.detail ? " " + now.detail : ""));
        if (now.marked) { marked = id; }
      });
      mark(node, "aria-activedescendant", marked);
    }

    // Offsets count a line end as two characters in the runtime and as one here.
    function offset(text, at) { return text.replace(/\n/g, "\r\n").slice(0, at).replace(/\r\n/g, "\n").length; }
    function write(entry) {
      if (composing) { return; }
      var control = entry.control, node = entry.node, text = control.value || "";
      if (node.value !== text) { node.value = text; }
      if (control.start === undefined) { return; }
      var start = offset(text, control.start), end = offset(text, control.start + control.length);
      if (node.selectionStart !== start || node.selectionEnd !== end) { node.setSelectionRange(start, end); }
    }

    function describe(controls) {
      latest = controls;
      var holds = layer.contains(document.activeElement), names = new Set();
      controls.forEach(function (control) {
        names.add(control.name);
        var entry = shown.get(control.name);
        if (entry && entry.control.kind !== control.kind) { entry.node.remove(); if (entry.arrow) { entry.arrow.remove(); } entry = null; order = ""; }
        if (!entry) { entry = make(control); shown.set(control.name, entry); }
        tell(entry, control);
      });
      shown.forEach(function (entry, name) {
        if (names.has(name)) { return; }
        entry.node.remove();
        if (entry.arrow) { entry.arrow.remove(); }
        shown.delete(name);
      });
      // Moving an element takes the focus from it, so they move only when their order changed.
      var now = controls.map(function (control) { return control.name + "\t" + (control.parent || ""); }).join("\n");
      if (now !== order) {
        order = now;
        placing = true;
        var before = holds ? document.activeElement : null;
        controls.forEach(function (control) {
          var parent = shown.get(control.parent);
          var entry = shown.get(control.name);
          (parent ? parent.node : layer).appendChild(entry.node);
          if (entry.arrow) { entry.node.after(entry.arrow); }
        });
        if (before && before !== document.activeElement && layer.contains(before)) { before.focus({ preventScroll: true }); }
        placing = false;
      }
      var holder = controls.find(function (control) { return control.focused; });
      focused = holder ? holder.name : "";
      // The owner may have put the focus on a row of a menu.
      if (holds && (!target().contains(document.activeElement) || loses(document.activeElement)) && !(quiet && !focused)) { focus(); }
    }

    // Where the left button is held down, and the clock of its next repeat.
    var held = null, repeats = 0, clock = 0;
    function letGo() {
      clearTimeout(clock);
      held = null;
      repeats = clock = 0;
    }
    // The runtime says so after each press that acts again while it is held. The next one waits for that, so
    // that they never pile up.
    function repeat(delay) {
      if (!held || clock) { return; }
      clock = setTimeout(function () {
        clock = 0;
        repeats += 1;
        send(["mouse", "repeat", held[0], held[1], 1, 0].join("\t"));
      }, repeats ? delay : delay * 5);
    }

    // The mouse. The elements over the canvas get its events; the runtime gets the place.
    var last = null, waiting = null, sentAt = 0, pressed = false;
    function at(event) {
      var corner = canvas.getBoundingClientRect();
      return [Math.round((event.clientX - corner.left) / ZOOM), Math.round((event.clientY - corner.top) / ZOOM)];
    }
    function mouse(kind, event) {
      var place = at(event);
      if (held) { held = place; }
      // MSForms' numbers for the buttons: left 1, right 2, middle 4.
      var button = kind === "mousemove" ? event.buttons & 7 : [1, 4, 2][event.button] || 0;
      send(["mouse", kind, place[0], place[1], button, shift(event)].join("\t"));
    }
    function move() {
      var event = waiting;
      waiting = null;
      if (!event) { return; }
      sentAt = performance.now();
      mouse("mousemove", event);
    }
    layer.addEventListener("pointermove", function (event) {
      var place = at(event).join();
      if (place === last) { return; }
      last = place;
      if (!waiting) { setTimeout(move, Math.max(0, sentAt + MOVE_EVERY - performance.now())); }
      waiting = event;
    });
    layer.addEventListener("pointerleave", function (event) {
      // Nothing stays lit under a pointer that has gone.
      if (event.buttons) { return; }
      waiting = null;
      last = null;
      send(["mouse", "mousemove", -1, -1, 0, 0].join("\t"));
    });
    function up(event) {
      window.removeEventListener("mouseup", up, true);
      letGo();
      move();
      mouse("mouseup", event);
      // The keys stay where they were, so no control keeps the look of having them.
      if (quiet && !layer.contains(document.activeElement)) { send("leave"); }
    }
    layer.addEventListener("mousedown", function (event) {
      event.preventDefault();
      pressed = true;
      move();
      if (!quiet && !layer.contains(document.activeElement)) { focus(); }
      if (event.button === 0) { held = at(event); }
      // As in Windows, the second press of a double click comes in place of a mousedown.
      mouse(event.detail && event.detail % 2 === 0 ? "dblclick" : "mousedown", event);
      if (quiet && event.target.matches("input:not([type=range])") && !event.target.disabled) { focus(); }
      window.addEventListener("mouseup", up, true);
    });
    layer.addEventListener("click", function (event) {
      // The native element must not change by itself: it says what the runtime says.
      event.preventDefault();
      var node = event.target.closest("[data-control]");
      var entry = node && shown.get(node.getAttribute("data-control"));
      var tab = event.target.closest("[role=tab]");
      var row = node && event.target.parentNode === node && event.target.at !== undefined ? event.target : null;
      if (row) {
        if (!pressed) { send("set\t" + entry.control.name + "\t" + row.at); }
      } else if (tab) {
        send("set\t" + entry.control.name + "\t" + Array.from(node.children).indexOf(tab));
      } else if (!pressed && entry && entry.control.enabled && event.target.matches("button, [type=checkbox], [type=radio]")) {
        // A screen reader's own way to press a control. It chooses a list's row without a press, by `change`.
        var place = event.target.getBoundingClientRect(), corner = canvas.getBoundingClientRect();
        var x = Math.round((place.left - corner.left + Math.min(place.width / 2, 8)) / ZOOM);
        var y = Math.round((place.top - corner.top + place.height / 2) / ZOOM);
        ["mousedown", "mouseup"].forEach(function (kind) { send(["mouse", kind, x, y, 1, 0].join("\t")); });
      }
      pressed = false;
      setTimeout(function () { describe(latest); }, 0);
    });
    layer.addEventListener("contextmenu", function (event) { event.preventDefault(); });
    layer.addEventListener("wheel", function (event) {
      var node = event.target.closest("[data-control]");
      if (!node || !event.deltaY) { return; }
      event.preventDefault();
      send("scroll\t" + node.getAttribute("data-control") + "\t" + (event.deltaY > 0 ? 3 : -3));
    }, { passive: false });

    // The text an input method is still composing shows in the element itself, over the control.
    function composes(event) { return event.isComposing || event.keyCode === 229 || event.key === "Dead"; }
    layer.addEventListener("compositionstart", function (event) {
      composing = true;
      event.target.style.opacity = "1";
    });
    layer.addEventListener("compositionend", function (event) {
      composing = false;
      event.target.style.opacity = "0";
      type(event.data);
      describe(latest);
    });
    function type(text) { Array.from(text || "").forEach(function (letter) { send("char\t" + letter); }); }
    function press(code) { ["keydown", "keyup"].forEach(function (kind) { send(["key", kind, code, 0, "", 0].join("\t")); }); }
    // Text without a key of its own: a phone's keyboard, the emoji panel, dictation.
    layer.addEventListener("beforeinput", function (event) {
      if (composing || event.inputType === "insertCompositionText") { return; }
      event.preventDefault();
      if (event.inputType === "insertText" || event.inputType === "insertReplacementText") { type(event.data); }
      else if (event.inputType === "deleteContentBackward") { press(8); }
      else if (event.inputType === "deleteContentForward") { press(46); }
      else if (event.inputType === "insertLineBreak" || event.inputType === "insertParagraph") { press(13); }
    });
    // The element was written without a key, by a reader or a test.
    layer.addEventListener("input", function (event) {
      var entry = shown.get(event.target.getAttribute("data-control"));
      if (!composing && entry && entry.writes && entry.node.value !== (entry.control.value || "")) {
        send("set\t" + entry.control.name + "\t" + entry.node.value);
      }
    });
    if (quiet || beside) {
      layer.addEventListener("focusout", function (event) {
        if (!placing && !layer.contains(event.relatedTarget)) { send("leave"); }
      });
    }
    function key(event) {
      if (quiet && !event.target.matches("input")) { return; }
      event.stopPropagation();
      if (composes(event)) { return; }
      var chord = shift(event) & 6, down = event.type === "keydown";
      // The browser answers this one with `paste`, which carries the text.
      if (down && (chord === 2 && event.key.toLowerCase() === "v" || event.shiftKey && event.key === "Insert")) { return; }
      event.preventDefault();
      send(["key", event.type, event.keyCode, shift(event), event.key, typing(event) ? 1 : 0].join("\t"));
    }
    layer.addEventListener("keydown", key);
    layer.addEventListener("keyup", key);
    layer.addEventListener("paste", function (event) {
      event.preventDefault();
      send("clipboard\t" + event.clipboardData.getData("text/plain"));
    });

    function draw(state) {
      layer.style.width = state.width * ZOOM + "px";
      layer.style.height = state.height * ZOOM + "px";
      // The pictures by their number. Each comes once, with the first drawing that has it.
      Object.keys(state.pictures || {}).forEach(function (id) {
        var image = new Image();
        image.onload = function () { if (drawn) { paint(); } };
        image.src = state.pictures[id];
        pictures.set(id, image);
      });
      drawn = state;
      paint();
    }
    var pictures = new Map(), drawn = null;
    function paint() {
      window.__dnacalcCalcForms.show(canvas, drawn, pictures, paint, true);
    }
    return { describe: describe, draw: draw, focus: focus, repeat: repeat, close: function () { receive = null; letGo(); } };
  }

  window.__dnacalcOwnForms = { open: open, look: look };
})();
