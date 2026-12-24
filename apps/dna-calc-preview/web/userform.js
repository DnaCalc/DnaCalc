// A VBA UserForm in the page (dc-3ir9d). The workbook's runtime sends the form as JSON (CalcVBA's
// forms::view: positions in CSS pixels, colours, fonts, lists) on the bridge's `@form` carrier;
// this draws it as Excel for Windows draws a form and sends the person's input back. It holds no
// form behaviour: which handler runs, default and cancel buttons, accelerators and option groups
// are decided by the runtime. Styles are set through the CSSOM (the page's policy has no inline
// styles).
(function () {
  "use strict";
  var carrier = window.__dnacalcFormCarrier;
  if (!carrier) { return; }
  var forms = new Map();
  var SYSTEM_FONT = "\"Segoe UI\", Tahoma, Arial, sans-serif";
  // The row of tabs over a MultiPage's or TabStrip's client area (Excel's, at 8-point Tahoma).
  var TAB_HEIGHT = 19;
  var RAISED = { borderStyle: "solid", borderWidth: "1px", borderColor: "#ffffff #696969 #696969 #ffffff" };

  function css(node, styles) {
    Object.keys(styles).forEach(function (key) { node.style[key] = styles[key]; });
    return node;
  }

  function element(tag, className) {
    var node = document.createElement(tag);
    if (className) { node.className = className; }
    return node;
  }

  function fontOf(font) {
    return {
      fontFamily: "\"" + font.name + "\", " + SYSTEM_FONT,
      fontSize: font.size + "px",
      fontWeight: font.bold ? "bold" : "normal",
      fontStyle: font.italic ? "italic" : "normal",
      textDecoration: [font.underline ? "underline" : "", font.strike ? "line-through" : ""].join(" ").trim() || "none"
    };
  }

  // A caption with its accelerator underlined, as Windows shows it.
  function setCaption(node, caption, accelerator) {
    node.textContent = "";
    var at = accelerator ? caption.toLowerCase().indexOf(accelerator.toLowerCase()) : -1;
    if (at < 0) { node.textContent = caption; return; }
    node.appendChild(document.createTextNode(caption.slice(0, at)));
    var key = element("u");
    key.textContent = caption.charAt(at);
    node.appendChild(key);
    node.appendChild(document.createTextNode(caption.slice(at + 1)));
  }

  function send(form, message) {
    var active = document.activeElement;
    var focus = active && active.closest && active.closest("[data-control]");
    if (focus && form.root.contains(focus)) { message.focus = focus.getAttribute("data-control"); }
    message.form = form.id;
    carrier.send(JSON.stringify(message));
  }

  // Text the person typed goes to the runtime one change at a time and comes back in its state.
  // An echo of text already sent must not undo keys typed since; text the form's code set does.
  function typed(form, name, input) {
    var node = form.nodes.get(name);
    node.sent.push(input.value);
    send(form, { event: "change", control: name, value: input.value });
  }

  function settle(node, input, text) {
    var at = node.sent.indexOf(text);
    if (at >= 0) {
      node.sent.splice(0, at + 1);
      if (node.sent.length) { return; }
    } else {
      node.sent = [];
    }
    if (input.value !== text) { input.value = text; }
  }

  function sunken(node) {
    return css(node, { border: "1px solid #7a7a7a", borderTopColor: "#696969", borderLeftColor: "#696969" });
  }

  function build(form, model) {
    var control = model;
    var box, input;
    var wrap = element("div", "dnacalc-uf-control");
    wrap.setAttribute("data-control", control.name);
    css(wrap, { position: "absolute", boxSizing: "border-box", overflow: "hidden" });
    switch (control.kind) {
      case "Label":
        box = element("div");
        css(box, { width: "100%", height: "100%", whiteSpace: control.wordWrap ? "normal" : "nowrap", overflow: "hidden", lineHeight: "1.2" });
        wrap.appendChild(box);
        break;
      case "TextBox":
        input = element(control.multiLine ? "textarea" : "input");
        if (!control.multiLine) { input.type = control.password ? "password" : "text"; }
        sunken(css(input, { width: "100%", height: "100%", boxSizing: "border-box", padding: "1px 3px", resize: "none", outline: "none", margin: "0" }));
        input.addEventListener("input", function () { typed(form, control.name, input); });
        wrap.appendChild(input);
        break;
      case "CommandButton":
      case "ToggleButton":
        input = element("button");
        input.type = "button";
        css(input, { width: "100%", height: "100%", boxSizing: "border-box", background: "#e1e1e1", border: "1px solid #adadad", padding: "0 4px", margin: "0", color: "inherit", font: "inherit" });
        input.addEventListener("click", function () { send(form, { event: "click", control: control.name }); });
        wrap.appendChild(input);
        break;
      case "CheckBox":
      case "OptionButton":
        box = element("label");
        css(box, { display: "flex", alignItems: "center", width: "100%", height: "100%", gap: "4px", cursor: "default" });
        input = element("input");
        input.type = control.kind === "CheckBox" ? "checkbox" : "radio";
        css(input, { margin: "0 0 0 1px", flex: "none" });
        // The runtime owns the value: it echoes the new state back.
        input.addEventListener("click", function (event) {
          event.preventDefault();
          send(form, { event: "click", control: control.name });
        });
        box.appendChild(input);
        box.appendChild(element("span"));
        wrap.appendChild(box);
        break;
      case "ListBox":
        input = element("select");
        input.size = 2;
        sunken(css(input, { width: "100%", height: "100%", boxSizing: "border-box", margin: "0", outline: "none" }));
        input.addEventListener("change", function () {
          if (input.multiple) {
            Array.prototype.forEach.call(input.options, function (option, index) {
              var was = form.selected.get(control.name) || [];
              if (Boolean(was[index]) !== option.selected) {
                send(form, { event: "selected", control: control.name, index: index, on: option.selected });
              }
            });
          } else {
            send(form, { event: "select", control: control.name, index: input.selectedIndex });
          }
        });
        wrap.appendChild(input);
        break;
      case "ComboBox":
        if (control.dropList) {
          input = element("select");
          input.addEventListener("change", function () { send(form, { event: "select", control: control.name, index: input.selectedIndex }); });
        } else {
          input = element("input");
          input.type = "text";
          var list = element("datalist");
          list.id = "dnacalc-uf-" + form.id + "-" + control.name;
          input.setAttribute("list", list.id);
          wrap.appendChild(list);
          input.addEventListener("input", function () { typed(form, control.name, input); });
        }
        sunken(css(input, { width: "100%", height: "100%", boxSizing: "border-box", margin: "0", padding: "0 2px", outline: "none" }));
        wrap.appendChild(input);
        break;
      case "Frame":
        box = element("fieldset");
        css(box, { width: "100%", height: "100%", boxSizing: "border-box", margin: "0", padding: "0", border: "1px solid #dcdcdc", position: "relative" });
        var legend = element("legend");
        css(legend, { padding: "0 2px", marginLeft: "6px" });
        box.appendChild(legend);
        wrap.appendChild(box);
        css(wrap, { overflow: "visible" });
        break;
      case "MultiPage":
      case "TabStrip":
        // Tabs above a client area; a MultiPage's controls are on its pages, in the client area.
        input = element("div", "dnacalc-uf-tabs");
        input.setAttribute("role", "tablist");
        css(input, { position: "absolute", left: "0", top: "0", height: TAB_HEIGHT + "px", display: "flex", alignItems: "flex-end", whiteSpace: "nowrap", outline: "none" });
        box = element("div", "dnacalc-uf-page");
        css(box, RAISED);
        css(box, { position: "absolute", left: "0", right: "0", top: (TAB_HEIGHT - 1) + "px", bottom: "0", boxSizing: "border-box" });
        input.addEventListener("click", function (event) {
          var tab = event.target.closest("[data-tab]");
          if (tab) { send(form, { event: "change", control: control.name, value: tab.getAttribute("data-tab") }); }
        });
        wrap.appendChild(box);
        wrap.appendChild(input);
        css(wrap, { overflow: "visible" });
        break;
      case "SpinButton":
        // Two arrow buttons: up and down, or left and right when wider than tall.
        input = element("div", "dnacalc-uf-spin");
        css(input, { display: "flex", width: "100%", height: "100%", outline: "none" });
        ["up", "down"].forEach(function (way) {
          var arrow = element("button");
          arrow.type = "button";
          arrow.tabIndex = -1;
          arrow.setAttribute("data-spin", way);
          css(arrow, RAISED);
          css(arrow, { flex: "1", margin: "0", padding: "0", background: "#f0f0f0", fontSize: "7px", lineHeight: "1", minWidth: "0", minHeight: "0", color: "#000000" });
          arrow.addEventListener("click", function () { send(form, { event: "spin", control: control.name, key: way }); });
          input.appendChild(arrow);
        });
        wrap.appendChild(input);
        break;
      case "ScrollBar":
        input = element("input");
        input.type = "range";
        css(input, { width: "100%", height: "100%", margin: "0" });
        input.addEventListener("input", function () { send(form, { event: "change", control: control.name, value: input.value }); });
        wrap.appendChild(input);
        break;
      default:
        // MultiPage, TabStrip and Image: their pages and pictures are not drawn yet (dc-3ir9d).
        box = element("div");
        css(box, { width: "100%", height: "100%", border: "1px dashed #a0a0a0", boxSizing: "border-box", color: "#6d6d6d", padding: "2px" });
        box.textContent = control.kind;
        wrap.appendChild(box);
    }
    form.nodes.set(control.name, { wrap: wrap, input: input, box: box, kind: control.kind, list: null, sent: [] });
    // The person moving the focus (a click, Tab) runs Exit and Enter in the runtime, which may
    // keep the focus where it was; a double click runs DblClick.
    wrap.addEventListener("focusin", function (event) {
      if (form.placing) { return; }
      var owner = event.target.closest("[data-control]");
      if (owner !== wrap) { return; }
      send(form, { event: "focus" });
    });
    wrap.addEventListener("dblclick", function (event) {
      if (event.target.closest("[data-control]") !== wrap) { return; }
      send(form, { event: "dblclick", control: control.name });
    });
    return wrap;
  }

  function apply(form, control) {
    var node = form.nodes.get(control.name);
    if (!node) { return; }
    var wrap = node.wrap, input = node.input;
    css(wrap, {
      left: control.left + "px", top: control.top + "px", width: control.width + "px", height: control.height + "px",
      display: control.visible ? "block" : "none", color: control.fore
    });
    css(wrap, fontOf(control.font));
    var opaque = !control.transparent;
    var text = control.caption;
    switch (node.kind) {
      case "Label":
        setCaption(node.box, text, control.accelerator);
        css(node.box, { textAlign: control.align, background: opaque ? control.back : "transparent", color: control.enabled ? control.fore : "#6d6d6d" });
        if (control.border) { css(node.box, { border: "1px solid #646464", boxSizing: "border-box" }); }
        break;
      case "TextBox":
        settle(node, input, control.text);
        css(input, { background: control.back, color: control.fore, textAlign: control.align, font: "inherit" });
        input.disabled = !control.enabled;
        input.readOnly = control.locked;
        if (control.password && !control.multiLine) { input.type = "password"; }
        break;
      case "CommandButton":
      case "ToggleButton":
        setCaption(input, text, control.accelerator);
        input.disabled = !control.enabled;
        css(input, {
          background: node.kind === "ToggleButton" && control.check ? "#cce4f7" : "#e1e1e1",
          borderColor: control["default"] ? "#0078d7" : "#adadad",
          boxShadow: control["default"] ? "inset 0 0 0 1px #0078d7" : "none"
        });
        break;
      case "CheckBox":
      case "OptionButton":
        input.checked = control.check === true;
        input.indeterminate = control.check === null && node.kind === "CheckBox";
        input.disabled = !control.enabled;
        setCaption(node.box.lastChild, text, control.accelerator);
        css(node.box, { background: opaque ? control.back : "transparent", color: control.enabled ? control.fore : "#6d6d6d" });
        break;
      case "ListBox":
      case "ComboBox":
        var rows = JSON.stringify(control.list);
        if (node.list !== rows) {
          node.list = rows;
          var target = input.tagName === "INPUT" ? node.wrap.querySelector("datalist") : input;
          target.textContent = "";
          control.list.forEach(function (row) {
            var option = element("option");
            option.textContent = row.slice(0, Math.max(1, control.columns)).join("  ");
            option.value = row[0] || "";
            target.appendChild(option);
          });
        }
        if (input.tagName === "SELECT") {
          input.multiple = node.kind === "ListBox" && control.multiSelect > 0;
          if (input.multiple) {
            Array.prototype.forEach.call(input.options, function (option, index) { option.selected = Boolean(control.selected[index]); });
            form.selected.set(control.name, control.selected.slice());
          } else if (input.selectedIndex !== control.index) {
            input.selectedIndex = control.index;
          }
          if (node.kind === "ListBox") { input.size = Math.max(2, control.list.length); }
        } else {
          settle(node, input, control.text);
        }
        input.disabled = !control.enabled;
        css(input, { background: control.back, color: control.fore, font: "inherit" });
        break;
      case "Frame":
        setCaption(node.box.firstChild, text, control.accelerator);
        css(node.box, { background: control.back });
        break;
      case "ScrollBar":
        input.min = Math.min(control.min, control.max); input.max = Math.max(control.min, control.max); input.value = control.number;
        input.disabled = !control.enabled;
        // Vertical when set so, or by shape (fmOrientationAuto): the minimum at the top, as Windows.
        css(input, { writingMode: control.orientation === 0 || control.orientation === -1 && control.height > control.width ? "vertical-lr" : "horizontal-tb" });
        break;
      case "SpinButton":
        var across = control.orientation === 1 || control.orientation === -1 && control.width > control.height;
        css(input, { flexDirection: across ? "row-reverse" : "column" });
        input.firstChild.textContent = across ? "\u25B6" : "\u25B2";
        input.lastChild.textContent = across ? "\u25C0" : "\u25BC";
        Array.prototype.forEach.call(input.children, function (arrow) { arrow.disabled = !control.enabled; });
        break;
      case "MultiPage":
      case "TabStrip":
        var tabs = JSON.stringify(control.pages) + ":" + control.number;
        if (node.list !== tabs) {
          node.list = tabs;
          input.textContent = "";
          control.pages.forEach(function (page, index) {
            var tab = element("span");
            var on = index === control.number;
            tab.setAttribute("data-tab", String(index));
            tab.setAttribute("role", "tab");
            tab.setAttribute("aria-selected", on ? "true" : "false");
            if (page.tip) { tab.title = page.tip; }
            css(tab, RAISED);
            css(tab, {
              borderBottomWidth: on ? "0" : "1px", padding: "1px 5px", marginLeft: index ? "-1px" : "0",
              height: (on ? TAB_HEIGHT : TAB_HEIGHT - 2) + "px", boxSizing: "border-box", background: control.back,
              position: "relative", zIndex: on ? "1" : "0", cursor: "default", lineHeight: (TAB_HEIGHT - 5) + "px"
            });
            setCaption(tab, page.caption, page.accelerator);
            input.appendChild(tab);
          });
        }
        css(node.box, { background: control.back });
        form.pages.set(control.name, control.number);
        break;
    }
    // A control on a MultiPage shows only while its page is the selected one.
    if (control.page !== null && control.page !== undefined && control.parent && form.pages.has(control.parent)
        && form.pages.get(control.parent) !== control.page) {
      css(wrap, { display: "none" });
    }
    if (input) {
      input.tabIndex = control.tabStop ? 0 : -1;
      input.title = control.tip || "";
    }
  }

  // Tab order is TabIndex order: the DOM follows it. Moving a node takes the focus from what it
  // holds, so the nodes move only when the order changed, and the focus is put back.
  function order(form, controls) {
    var key = controls.map(function (control) { return control.name + ":" + control.tab; }).join(",");
    if (form.order === key) { return; }
    form.order = key;
    var active = document.activeElement;
    controls.slice().sort(function (a, b) { return a.tab - b.tab; }).forEach(function (control) {
      var node = form.nodes.get(control.name);
      if (node && node.wrap.parentNode) { node.wrap.parentNode.appendChild(node.wrap); }
    });
    if (active && active !== document.activeElement && form.root.contains(active)) { active.focus(); }
  }

  // Puts the window's corner at `left` and `top`; null keeps that edge where it is.
  function place(form, left, top) {
    var box = form.window.getBoundingClientRect();
    css(form.window, {
      transform: "none", left: (left === null ? box.left : left) + "px", top: (top === null ? box.top : top) + "px"
    });
  }

  function update(form, state) {
    if (state.caption !== undefined) { form.caption.textContent = state.caption; }
    if (form.drawing) {
      if (state.steps) { form.drawing.draw(state); }
      if (state.controls) { form.drawing.describe(state.controls); }
      if (state.pointer !== undefined) { form.drawing.point(state.pointer); }
      if (state.repeat !== undefined) { form.drawing.repeat(state.repeat); }
      return;
    }
    css(form.client, { width: state.width + "px", height: state.height + "px", background: state.back, color: state.fore });
    css(form.client, fontOf(state.font));
    // Left and Top as code last set them; a state that repeats them leaves a moved window alone.
    var left = state.left === undefined ? null : state.left, top = state.top === undefined ? null : state.top;
    if (form.left !== left || form.top !== top) {
      place(form, left === null || form.left === left ? null : left, top === null || form.top === top ? null : top);
      form.left = left; form.top = top;
    }
    state.controls.forEach(function (control) { apply(form, control); });
    order(form, state.controls);
    // The runtime's focus wins when it decided the focus again (`focusSerial`): code's SetFocus,
    // or a handler that kept the focus where it was (Cancel). A state sent before the person's
    // last move carries the older serial and leaves the focus alone.
    if (state.focusSerial !== form.focusSerial) {
      form.focusSerial = state.focusSerial;
      var active = document.activeElement;
      var holder = active && active.closest && active.closest("[data-control]");
      var shown = holder && form.root.contains(holder) ? holder.getAttribute("data-control") : null;
      var node = state.focus && form.nodes.get(state.focus);
      var target = node && (node.input || node.wrap);
      if (target && target.focus && state.focus !== shown) {
        form.placing = true;
        target.focus();
        form.placing = false;
      }
    }
  }

  // A form of the CalcForms library, which calcforms.js draws in the window's client area.
  function openDrawn(form, model) {
    css(form.client, { width: model.width + "px", height: model.height + "px" });
    form.caption.textContent = model.caption;
    document.body.appendChild(form.root);
    if (model.left !== null || model.top !== null) { place(form, model.left, model.top); }
    forms.set(form.id, form);
    form.drawing = window.__dnacalcCalcForms.open(form.client, model.caption, function (turn) {
      carrier.send(JSON.stringify({ form: form.id, turn: turn }));
    });
  }

  function open(model) {
    var form = { id: model.form, nodes: new Map(), selected: new Map(), pages: new Map(), focusSerial: null, placing: false, left: null, top: null };
    var cover = element("div", "dnacalc-uf-cover");
    css(cover, { position: "fixed", inset: "0", zIndex: "10000", background: "transparent" });
    if (!model.modal) { css(cover, { pointerEvents: "none" }); }
    var win = element("div", "dnacalc-uf-window");
    win.setAttribute("role", "dialog");
    win.setAttribute("aria-label", model.caption);
    // StartUpPosition: the page is both the application (1) and the screen (2) a form is centred on;
    // 0 (Manual) and 3 (Windows Default) start in the corner, and Left and Top move them.
    var centred = model.startUp !== 0 && model.startUp !== 3;
    css(win, {
      position: "absolute", left: centred ? "50%" : "0", top: centred ? "50%" : "0",
      transform: centred ? "translate(-50%, -50%)" : "none", pointerEvents: "auto",
      background: "#ffffff", border: "1px solid #7a7a7a", boxShadow: "0 8px 24px rgba(0,0,0,0.28)",
      fontFamily: SYSTEM_FONT, userSelect: "none"
    });
    var title = element("div", "dnacalc-uf-title");
    css(title, { height: "30px", display: "flex", alignItems: "center", paddingLeft: "8px", fontSize: "12px", color: "#000000", cursor: "default" });
    var caption = element("span");
    css(caption, { flex: "1", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" });
    var close = element("button", "dnacalc-uf-close");
    close.type = "button";
    close.setAttribute("aria-label", "Close");
    close.textContent = "✕";
    css(close, { width: "46px", height: "30px", border: "none", background: "transparent", fontSize: "12px", cursor: "default" });
    close.addEventListener("mouseenter", function () { css(close, { background: "#e81123", color: "#ffffff" }); });
    close.addEventListener("mouseleave", function () { css(close, { background: "transparent", color: "#000000" }); });
    close.addEventListener("click", function () { send(form, { event: "close" }); });
    title.appendChild(caption);
    title.appendChild(close);
    var client = element("div", "dnacalc-uf-client");
    css(client, { position: "relative", overflow: "hidden", margin: "0 5px 5px 5px", userSelect: "text" });
    win.appendChild(title);
    win.appendChild(client);
    cover.appendChild(win);
    form.root = cover; form.window = win; form.client = client; form.caption = caption;
    // Moving the window by its title bar.
    title.addEventListener("pointerdown", function (event) {
      if (event.target === close) { return; }
      var box = win.getBoundingClientRect();
      var dx = event.clientX - box.left, dy = event.clientY - box.top;
      css(win, { transform: "none", left: box.left + "px", top: box.top + "px" });
      function move(e) { css(win, { left: (e.clientX - dx) + "px", top: (e.clientY - dy) + "px" }); }
      function up() { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); }
      window.addEventListener("pointermove", move);
      window.addEventListener("pointerup", up);
    });
    if (model.drawn) {
      openDrawn(form, model);
      return;
    }
    // Controls, inside their Frames.
    model.controls.forEach(function (control) {
      var wrap = build(form, control);
      var parent = control.parent && form.nodes.get(control.parent);
      (parent ? parent.box : client).appendChild(wrap);
    });
    win.addEventListener("keydown", function (event) {
      if (event.key === "Enter" || event.key === "Escape") {
        var active = document.activeElement;
        if (event.key === "Enter" && active && active.tagName === "TEXTAREA") { return; }
        event.preventDefault();
        send(form, { event: "key", key: event.key });
      } else if (event.altKey && event.key.length === 1) {
        event.preventDefault();
        send(form, { event: "key", key: event.key, alt: true });
      }
    });
    document.body.appendChild(cover);
    forms.set(form.id, form);
    update(form, model);
    if (!model.focus) {
      var first = win.querySelector("input, textarea, select, button:not(.dnacalc-uf-close)");
      if (first) { first.focus(); }
    }
  }

  if (window.__dnacalcCalcForms) {
    window.__dnacalcCalcForms.followLetters(function (widths) { carrier.send("letters\t" + JSON.stringify(widths)); });
  }
  carrier.listen(function (text) {
    var message = JSON.parse(text);
    if (message.open) { open(message.open); }
    else if (message.state) {
      var form = forms.get(message.state.form);
      if (form) { update(form, message.state); }
    } else if (message.copy !== undefined) {
      // The key that asked for it was pressed just now, which is what a browser allows it for.
      navigator.clipboard.writeText(message.copy).catch(function (error) { console.error("The form's text was not copied:", error); });
    } else if (message.close !== undefined) {
      var shown = forms.get(message.close);
      if (shown) { shown.root.remove(); forms.delete(message.close); }
    }
  });
})();
