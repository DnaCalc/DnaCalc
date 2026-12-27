// The windows of VBA UserForms in the page (dc-3ir9d). The workbook's runtime opens a window by a JSON message on
// the bridge's `@form` carrier; calcforms.js draws the form in it, in CSS pixels, and sends the person's input back.
// This file has no form behaviour. Styles are set through the CSSOM (the page's policy has no inline styles).
(function () {
  "use strict";
  var carrier = window.__dnacalcFormCarrier;
  if (!carrier) { return; }
  var forms = new Map();
  var SYSTEM_FONT = "\"Segoe UI\", Tahoma, Arial, sans-serif";

  function css(node, styles) {
    Object.keys(styles).forEach(function (key) { node.style[key] = styles[key]; });
    return node;
  }

  function element(tag, className) {
    var node = document.createElement(tag);
    if (className) { node.className = className; }
    return node;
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
    if (state.steps) { form.drawing.draw(state); }
    if (state.controls) { form.drawing.describe(state.controls); }
    if (state.pointer !== undefined) { form.drawing.point(state.pointer); }
    if (state.repeat !== undefined) { form.drawing.repeat(state.repeat); }
  }

  function open(model) {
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
    close.addEventListener("click", function () { carrier.send(JSON.stringify({ form: model.form, event: "close" })); });
    title.appendChild(caption);
    title.appendChild(close);
    var client = element("div", "dnacalc-uf-client");
    css(client, { width: model.width + "px", height: model.height + "px", position: "relative", overflow: "hidden", margin: "0 5px 5px 5px", userSelect: "text" });
    win.appendChild(title);
    win.appendChild(client);
    cover.appendChild(win);
    caption.textContent = model.caption;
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
    document.body.appendChild(cover);
    var form = { root: cover, window: win, caption: caption };
    if (model.left !== null || model.top !== null) { place(form, model.left, model.top); }
    forms.set(model.form, form);
    form.drawing = window.__dnacalcCalcForms.open(client, model.caption, function (turn) {
      carrier.send(JSON.stringify({ form: model.form, turn: turn }));
    });
  }

  if (window.__dnacalcCalcForms) {
    window.__dnacalcCalcForms.followLetters(function (widths) { carrier.send("letters\t" + JSON.stringify(widths)); });
  }
  carrier.listen(function (text) {
    // An add-in's dialog box, which the page itself draws (dna_kit::addin_dialog).
    if (text.startsWith("dialog:")) { return; }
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
