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
    return TOKENS.map(function (token) {
      var color = styles.getPropertyValue("--dna-" + token).trim();
      if (!color) { return -1; }
      probe.fillStyle = "#000000";
      probe.fillStyle = color;
      return /^#[0-9a-f]{6}$/.test(probe.fillStyle) ? parseInt(probe.fillStyle.slice(1), 16) : -1;
    });
  }

  // `quiet`: only a field takes the focus on a click, and the keys at the other controls are the owner's.
  function open(client, canvas, layer, receive, quiet) {
    // After `close` nobody listens, but a timer or the end of a click can still come.
    function send(message) { if (receive) { receive(message); } }
    var shown = new Map(), order = "", focused = "", placing = false, composing = false, latest = [];
    var group = "dna-form-" + (nextGroup += 1);

    function target() { return shown.has(focused) ? shown.get(focused).node : layer; }
    function focus() {
      placing = true;
      target().focus({ preventScroll: true });
      placing = false;
    }

    function element(control) {
      switch (control.kind) {
        case "text": return document.createElement(control.lines ? "textarea" : "input");
        case "check": case "choice": case "combo": return document.createElement("input");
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
      if (kind !== "group" && kind !== "ribbon-group") { node.style.opacity = "0"; }
      if (kind === "ribbon-group") { node.setAttribute("role", "group"); node.style.pointerEvents = "none"; }
      if (kind === "group") { node.className = "dna-form-group"; node.setAttribute("role", "group"); node.style.pointerEvents = "none"; }
      if (kind === "text" && !control.lines) { node.type = control.secret ? "password" : "text"; }
      if (kind === "check") { node.type = "checkbox"; }
      if (kind === "choice") { node.type = "radio"; node.name = group + control.group; }
      if (kind === "button" || kind === "toggle" || kind === "ribbon") { node.type = "button"; }
      if (kind === "list") { node.multiple = control.many; node.size = 4; }
      if (kind === "combo") { node.setAttribute("role", "combobox"); node.setAttribute("aria-expanded", "false"); }
      if (kind === "tabs") { node.setAttribute("role", "tablist"); }
      if (kind === "menu") {
        node.setAttribute("role", "menu");
        node.style.overflow = "hidden";
        // The runtime scrolls the rows, and places the elements anew.
        node.addEventListener("scroll", function () { node.scrollTop = 0; });
      }
      if (kind === "tree") {
        node.setAttribute("role", "tree");
        node.style.overflow = "hidden";
        node.addEventListener("scroll", function () { node.scrollTop = 0; });
      }
      if (kind === "spin") { node.setAttribute("role", "presentation"); }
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

    // The arrow of a split button is a button of its own, over the first one.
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
      if (below) { box(entry.arrow, x, y + 31.5, w, h - 31.5); } else { box(entry.arrow, x + w - 11.25, y, 11.25, h); }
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
      else if (kind !== "spin" && kind !== "menu") { mark(node, "aria-label", control.label || null); }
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
          var chosen = (control.value || []).indexOf(at) >= 0;
          if (option.selected !== chosen) { option.selected = chosen; }
        });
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
      } else if (kind === "menu") {
        menu(node, control);
      } else if (kind === "tree") {
        tree(entry, control);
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

    function menu(node, control) {
      var marked = null;
      parts(node, control.menu.length, "button").forEach(function (row, at) {
        var now = control.menu[at], item = now.kind === "item", id = group + "-" + control.name + "-" + at;
        row.type = "button";
        row.tabIndex = -1;
        row.onfocus = function () { send("mark\t" + control.name + "\t" + at); };
        row.style.position = "absolute";
        box(row, 0, now.top, control.place[2], now.height);
        // The rows of the last menu may have left theirs.
        Array.from(row.attributes).forEach(function (old) {
          if (/^(data-|disabled$|title$|aria-)/.test(old.name) && !(now.marks || []).some(function (pair) { return pair[0] === old.name; })) { row.removeAttribute(old.name); }
        });
        mark(row, "id", id);
        mark(row, "role", item ? now.checked ? "menuitemcheckbox" : "menuitem" : now.kind === "line" ? "separator" : "presentation");
        mark(row, "aria-checked", item && now.checked ? "true" : null);
        mark(row, "aria-disabled", item && !now.enabled ? "true" : null);
        mark(row, "aria-haspopup", item && now.submenu !== null ? "menu" : null);
        mark(row, "aria-expanded", item && now.submenu !== null ? String(now.submenu) : null);
        mark(row, "aria-keyshortcuts", now.shortcut || null);
        (now.marks || []).forEach(function (pair) { mark(row, pair[0], pair[1]); });
        words(row, now.caption || "");
        if (now.marked) { marked = id; }
      });
      mark(node, "aria-activedescendant", marked);
    }

    // Each row is a label with its check box and, over its arrow, a button. The rows far out of view have none.
    function tree(entry, control) {
      var node = entry.node, marked = null;
      parts(node, control.tree.length, "label").forEach(function (row, at) {
        var now = control.tree[at], id = group + "-" + control.name + "-" + now.row;
        if (!row.firstChild) { row.append(document.createElement("input"), document.createElement("span"), document.createElement("button")); }
        var check = row.children[0], arrow = row.children[2];
        row.style.position = check.style.position = arrow.style.position = "absolute";
        box(arrow, now.left, 0, 11.25, now.height);
        arrow.type = "button";
        arrow.tabIndex = -1;
        arrow.hidden = now.open === null;
        mark(arrow, "aria-label", now.open ? "Close" : "Open");
        box(row, 0, now.top, control.place[2], now.height);
        box(check, now.left + 11.25, 0, 13.5, now.height);
        style(check, { margin: "0" });
        mark(row, "id", id);
        mark(row, "role", "treeitem");
        mark(row, "aria-level", now.level + 1);
        mark(row, "aria-posinset", now.place);
        mark(row, "aria-setsize", now.of);
        mark(row, "aria-expanded", now.open === null ? null : String(now.open));
        mark(row, "aria-checked", now.checked === null ? "mixed" : String(now.checked));
        check.type = "checkbox";
        check.tabIndex = -1;
        check.onfocus = function () { node.focus({ preventScroll: true }); };
        mark(check, "value", now.name);
        mark(check, "data-row", now.row);
        check.checked = now.checked === true;
        check.indeterminate = now.checked === null;
        words(row.children[1], now.text);
        row.rowMarks = attributes(check, now.marks, row.rowMarks);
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
        if (control.kind === "hole") { return; }
        names.add(control.name);
        var entry = shown.get(control.name);
        if (entry && entry.control.kind !== control.kind) { entry.node.remove(); entry = null; order = ""; }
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
        controls.forEach(function (control) {
          if (control.kind === "hole") { return; }
          var parent = shown.get(control.parent);
          var entry = shown.get(control.name);
          (parent ? parent.node : layer).appendChild(entry.node);
          if (entry.arrow) { entry.node.after(entry.arrow); }
        });
        placing = false;
      }
      var holder = controls.find(function (control) { return control.focused; });
      focused = holder ? holder.name : "";
      // The owner may have put the focus on a row of a menu.
      if (holds && !target().contains(document.activeElement) && !(quiet && !focused)) { focus(); }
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
    }
    layer.addEventListener("mousedown", function (event) {
      event.preventDefault();
      pressed = true;
      move();
      if (!quiet && !layer.contains(document.activeElement)) { focus(); }
      if (event.button === 0) { held = at(event); }
      // As in Windows, the second press of a double click comes in place of a mousedown.
      mouse(event.detail && event.detail % 2 === 0 ? "dblclick" : "mousedown", event);
      if (quiet && event.target.matches("input") && !event.target.disabled) { focus(); }
      window.addEventListener("mouseup", up, true);
    });
    // A screen reader's own way to press a control. It chooses a list's row without a press, by `change`.
    function pressOn(element) {
      var place = element.getBoundingClientRect(), corner = canvas.getBoundingClientRect();
      var x = Math.round((place.left - corner.left + Math.min(place.width / 2, 8)) / ZOOM);
      var y = Math.round((place.top - corner.top + place.height / 2) / ZOOM);
      ["mousedown", "mouseup"].forEach(function (kind) { send(["mouse", kind, x, y, 1, 0].join("\t")); });
    }
    layer.addEventListener("click", function (event) {
      // The native element must not change by itself: it says what the runtime says.
      event.preventDefault();
      var node = event.target.closest("[data-control]");
      var entry = node && shown.get(node.getAttribute("data-control"));
      var tab = event.target.closest("[role=tab]");
      var row = event.target.closest("[role=menu] > button");
      var branch = event.target.closest("[role=treeitem]");
      if (branch) {
        if (!pressed && event.target.matches("button")) { pressOn(event.target); }
        else if (!pressed) { send("set\t" + entry.control.name + "\t" + branch.firstChild.getAttribute("data-row")); }
      } else if (row) {
        if (!pressed) { send("set\t" + entry.control.name + "\t" + Array.from(node.children).indexOf(row)); }
      } else if (tab) {
        send("set\t" + entry.control.name + "\t" + Array.from(node.children).indexOf(tab));
      } else if (!pressed && entry && entry.control.enabled && event.target.matches("button, [type=checkbox], [type=radio]")) {
        pressOn(event.target);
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
    if (quiet) {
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
      var scale = ZOOM * (window.devicePixelRatio || 1);
      var width = Math.round(state.width * scale), height = Math.round(state.height * scale);
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width; canvas.height = height;
        canvas.style.width = layer.style.width = state.width * ZOOM + "px";
        canvas.style.height = layer.style.height = state.height * ZOOM + "px";
      }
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
      window.__dnacalcCalcForms.draw(canvas, drawn.steps, ZOOM * (window.devicePixelRatio || 1), pictures);
    }
    return { describe: describe, draw: draw, focus: focus, repeat: repeat, close: function () { receive = null; letGo(); } };
  }

  window.__dnacalcOwnForms = { open: open, look: look };
})();
