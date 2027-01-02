// A form of the CalcForms library in the page. The workbook's runtime decides everything and sends
// the form as a list of drawing steps (crates/calc-form-drawing); this draws them on a canvas
// and sends back the mouse and the keys. Positions are in points.
(function () {
  "use strict";
  var FACE = "Tahoma, \"Segoe UI\", \"DejaVu Sans\", sans-serif";
  var ZOOM = 96 / 72;
  // The shortest time between two reports of a moving mouse, in ms.
  var MOVE_EVERY = 50;

  // The faces whose letters the runtime knows, the default one first, and what stands in for each.
  var SERIF = "\"Liberation Serif\", \"DejaVu Serif\", serif", MONO = "\"Liberation Mono\", \"DejaVu Sans Mono\", monospace";
  var FACES = {
    "tahoma": FACE, "arial": "Arial, \"Liberation Sans\", sans-serif", "calibri": "Calibri, Carlito, sans-serif",
    "segoe ui": "\"Segoe UI\", " + FACE, "verdana": "Verdana, \"DejaVu Sans\", sans-serif",
    "microsoft sans serif": "\"Microsoft Sans Serif\", Arial, \"Liberation Sans\", sans-serif",
    "cambria": "Cambria, Caladea, " + SERIF, "times new roman": "\"Times New Roman\", " + SERIF,
    "georgia": "Georgia, " + SERIF, "consolas": "Consolas, " + MONO, "courier new": "\"Courier New\", " + MONO
  };
  // `style`: 1 bold, 2 italic, 3 both.
  function fontOf(face, style, size) {
    return (style & 2 ? "italic " : "") + (style & 1 ? "bold " : "") + size + "px " + (FACES[face] || FACE);
  }

  // DNA Calc's own windows are written in Segoe UI. A desktop's theme can have another font for them (--dna-ui-font), and
  // a workbook's forms keep theirs. The theme's font is drawn smaller where its letters are higher or wider, because the
  // places in our windows are made for Segoe UI.
  var theme = { family: "", fit: 1, font: null, widths: null, of: null };
  function themed() {
    var family = getComputedStyle(document.documentElement).getPropertyValue("--dna-ui-font").trim();
    var name = family && [family, (window.__dnacalcHostDesktop || {}).letters || 0].join();
    if (theme.name === name) { return theme; }
    theme = { name: name, family: family, fit: 1, font: null, widths: null, of: null };
    if (!family) { return theme; }
    theme.font = function (style, size) {
      return (style & 2 ? "italic " : "") + (style & 1 ? "bold " : "") + size + "px " + family + ", " + FACES[OWN];
    };
    var canvas = document.createElement("canvas").getContext("2d");
    canvas.fontKerning = "none";
    function sizes(font) {
      canvas.font = font;
      var line = canvas.measureText("The quick brown fox jumps over the lazy dog 0123456789");
      return [line.fontBoundingBoxAscent + line.fontBoundingBoxDescent, line.width];
    }
    var own = sizes(fontOf(OWN, 0, 1000)), its = sizes(theme.font(0, 1000));
    theme.fit = Math.min(1, Math.max(own[0], 1330) / its[0], 1.12 * own[1] / its[1]);
    return theme;
  }
  // The letter widths for our own windows, and a name for them that changes when they do.
  function ownWidths() {
    var widths = letterWidths(), theme = themed();
    if (!theme.family) { return widths; }
    if (theme.of !== widths) {
      var canvas = document.createElement("canvas").getContext("2d"), tables = widths.tables.slice();
      canvas.fontKerning = "none";
      var mine = [0, 1, 2, 3].map(function (style) {
        canvas.font = theme.font(style, 1000);
        return tables.push(numbersOf(canvas, theme.fit)) - 1;
      });
      theme.widths = { ranges: widths.ranges, tables: tables, faces: widths.faces.map(function (face) { return face[0] === OWN ? [OWN, mine] : face; }) };
      theme.of = widths;
    }
    return theme.widths;
  }
  function ownLetters() { return themed().name; }
  function numbersOf(canvas, fit) {
    function part(number) { return Math.round(number * 10 * fit); }
    var line = canvas.measureText("Hg");
    var numbers = [part(line.fontBoundingBoxAscent), part(line.fontBoundingBoxDescent), part(canvas.measureText("\u4e00").width)];
    RANGES.forEach(function (range) {
      for (var code = range[0]; code <= range[1]; code++) { numbers.push(part(canvas.measureText(String.fromCharCode(code)).width)); }
    });
    return numbers;
  }

  // The width of each letter: the runtime lays text out with them. Numbers are ten-thousandths of
  // the font size. Faces and styles that this computer draws alike share a table. Measuring every letter
  // of every face takes seconds, and one text in every font still half a second, because the computer reads
  // each font for it. So the browser keeps the tables, a start takes them as they are, and later, when the
  // page has nothing to do, one text in every font shows whether they still hold. The very first time, the
  // face of DNA Calc's own windows stands in for all of them until the page has had time for the rest.
  var KEPT = "dnacalc.letter-widths.1", OWN = "segoe ui";
  var RANGES = [[0x20, 0x7e], [0xa0, 0x17f], [0x384, 0x3ce], [0x400, 0x45f], [0x2010, 0x2026], [0x20a0, 0x20bf], [0x2190, 0x2193], [0x2460, 0x2473]];
  // `widths`, and `next`: what is left to do when the page has time, one face a call; true while there is more.
  var letters = null;
  function measured() {
    if (letters) { return letters; }
    var canvas = document.createElement("canvas").getContext("2d");
    canvas.fontKerning = "none";
    function part(number) { return Math.round(number * 10); }
    var sample = "Hg\u0160\u00e9\u03c0\u0416\u20ac";
    for (var letter = 0x20; letter < 0x7f; letter++) { sample += String.fromCharCode(letter); }
    var faces = Object.keys(FACES);
    function markOf(face) {
      return [0, 1, 2, 3].map(function (style) {
        canvas.font = fontOf(face, style, 1000);
        var line = canvas.measureText(sample);
        return [part(line.width), part(line.fontBoundingBoxAscent), part(line.fontBoundingBoxDescent)].join();
      }).join(" ");
    }
    function anew() {
      var tables = [], known = new Map(), of = {}, marks = {};
      function measure(face) {
        marks[face] = markOf(face);
        of[face] = [0, 1, 2, 3].map(function (style) {
          canvas.font = fontOf(face, style, 1000);
          var numbers = numbersOf(canvas, 1);
          var words = numbers.join();
          if (!known.has(words)) { known.set(words, tables.push(numbers) - 1); }
          return known.get(words);
        });
        letters.widths = { ranges: RANGES, tables: tables, faces: faces.map(function (face) { return [face, of[face] || of[OWN]]; }) };
      }
      letters = {
        next: function () {
          var left = faces.filter(function (face) { return !of[face]; });
          if (left.length) { measure(left[0]); }
          if (left.length > 1) { return true; }
          letters.next = null;
          try { localStorage.setItem(KEPT, JSON.stringify({ mark: navigator.userAgent, faces: marks, widths: letters.widths })); } catch {}
          return false;
        }
      };
      measure(OWN);
    }
    var kept = null;
    try { kept = JSON.parse(localStorage.getItem(KEPT)); } catch {}
    if (kept && kept.mark === navigator.userAgent && kept.faces) {
      var left = faces.slice();
      letters = {
        widths: kept.widths,
        next: function () {
          var face = left.pop();
          if (markOf(face) !== kept.faces[face]) { anew(); return true; }
          if (left.length) { return true; }
          letters.next = null;
          return false;
        }
      };
    } else { anew(); }
    return letters;
  }
  function letterWidths() { return measured().widths; }
  // Gives `tell` the widths there are now, and once more when it finds that they differ.
  function followLetters(tell) {
    var told = letterWidths();
    tell(told);
    if (!letters.next) { return; }
    var idle = window.requestIdleCallback || function (run) { setTimeout(run, 200); };
    function more() {
      if (letters.next && letters.next()) { idle(more); } else if (letters.widths !== told) { tell(letters.widths); }
    }
    setTimeout(function () { idle(more); }, 5000);
  }

  // The canvases on the page, each with what draws it anew. The scale changes when a window goes to another
  // screen or a person zooms the page: a canvas drawn before that would be stretched.
  var onPage = new Map(), watched = null;
  function redrawAll() {
    watched = null;
    Array.from(onPage).forEach(function (pair) {
      if (pair[0].isConnected) { pair[1](); } else { onPage.delete(pair[0]); }
    });
  }
  // A window in the middle of another easily stands on half a pixel, and the browser then blurs what is in it.
  // So each canvas moves to the nearest whole one. That is once a frame, when everything has its place, and again
  // when its window gets another size after that: a window in the middle then stands elsewhere.
  // A browser counts places in 1/64 of a CSS pixel and cuts off what is finer, so an offset is a number of those.
  var moved = 0, STEPS = 64;
  function align() {
    moved = 0;
    var ratio = window.devicePixelRatio || 1;
    var places = Array.from(onPage.keys()).filter(function (canvas) { return canvas.isConnected; }).map(function (canvas) {
      var place = canvas.getBoundingClientRect();
      return [canvas, "left", place.left, "top", place.top];
    });
    // What is on a whole pixel stays there. The browser counts in parts of a screen pixel where the window's scale is
    // not 1, so a place read back differs a little from the one asked for: without this margin the canvas would step
    // to and fro each time, and from halfway between two pixels by a whole one.
    var near = (ratio + 1) / STEPS;
    function put(canvas, side, at) {
      var moved = parseFloat(canvas.style[side]) || 0, pixel = at * ratio;
      if (Math.abs(pixel - Math.round(pixel)) <= near && Math.abs(moved * ratio) <= 0.5 + near) { return; }
      var own = at - moved, wanted = Math.round(own * ratio) / ratio - own;
      var now = Math.round(wanted * STEPS) / STEPS + "px";
      if (canvas.style[side] !== now) { canvas.style[side] = now; }
    }
    places.forEach(function (place) {
      put(place[0], place[1], place[2]);
      put(place[0], place[3], place[4]);
    });
  }
  function alignSoon() { if (!moved && onPage.size) { moved = requestAnimationFrame(align); } }
  window.addEventListener("resize", alignSoon);
  var resized = new ResizeObserver(alignSoon);
  // The page's own room too: a scroll bar takes some of it and tells no one.
  resized.observe(document.documentElement);
  function keepSharp(canvas, redraw) {
    Array.from(onPage.keys()).forEach(function (other) { if (!other.isConnected) { onPage.delete(other); } });
    if (!onPage.has(canvas)) {
      canvas.style.position = "relative";
      var around = canvas.closest("dialog");
      if (around) { resized.observe(around, { box: "border-box" }); }
    }
    onPage.set(canvas, redraw);
    alignSoon();
    if (!watched) {
      watched = matchMedia("(resolution: " + (window.devicePixelRatio || 1) + "dppx)");
      watched.addEventListener("change", redrawAll, { once: true });
    }
  }

  // Shows a form, `width` by `height` points large. Each pixel of the canvas is one of the screen: the canvas is
  // a whole number of them, and the margins make up for what the form has more or less. `redraw` is called when
  // the form has to be shown again.
  // `own`: one of DNA Calc's own windows, in the font of the desktop's theme where that has one.
  function show(canvas, state, pictures, redraw, own) {
    var ratio = window.devicePixelRatio || 1, scale = ZOOM * ratio;
    var width = Math.round(state.width * scale), height = Math.round(state.height * scale);
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    canvas.style.width = width / ratio + "px";
    canvas.style.height = height / ratio + "px";
    canvas.style.marginRight = state.width * ZOOM - width / ratio + "px";
    canvas.style.marginBottom = state.height * ZOOM - height / ratio + "px";
    draw(canvas, state.steps, scale, pictures, own ? themed() : null);
    keepSharp(canvas, redraw);
  }

  // Everything is drawn in pixels of the screen, and what has straight edges begins and ends at whole ones.
  // Without `alpha` the browser gives letters the same colored edges as the page's own text; a form fills all
  // of its canvas.
  function draw(canvas, steps, scale, pictures, theme) {
    var c = canvas.getContext("2d", { alpha: false });
    c.setTransform(1, 0, 0, 1, 0, 0);
    c.fontKerning = "none";
    var ground = steps.find(function (step) { return step[0] === "fill"; });
    c.fillStyle = "#ffffff";
    c.fillRect(0, 0, canvas.width, canvas.height);
    if (ground) { c.fillStyle = ground[5]; c.fillRect(0, 0, canvas.width, canvas.height); }
    // From the points of a step to pixels: the scale and the place of its upper left corner.
    var now = { sx: scale, sy: scale, tx: 0, ty: 0 }, before = [];
    function px(x) { return x * now.sx + now.tx; }
    function py(y) { return y * now.sy + now.ty; }
    // A rectangle on whole pixels. What has a size keeps at least one.
    function whole(x, y, w, h) {
      var left = Math.round(px(x)), top = Math.round(py(y));
      return [
        left, top,
        w > 0 ? Math.max(1, Math.round(px(x + w)) - left) : 0,
        h > 0 ? Math.max(1, Math.round(py(y + h)) - top) : 0
      ];
    }
    function rect(at, color) { c.fillStyle = color; c.fillRect(at[0], at[1], at[2], at[3]); }
    function thickness(width) { return Math.max(1, Math.round(width * now.sy)); }
    // The middle of a line that covers whole pixels.
    function middle(at, thick) { return Math.round(at - thick / 2) + thick / 2; }
    // A small arrow is as sharp and as even everywhere when its straight side stands on a whole pixel and its
    // point in the middle of one: how far to move it for that.
    function sharpen(points) {
      for (var one = 0; one < 6; one += 2) {
        var two = (one + 2) % 6, tip = (one + 4) % 6, x = px(points[one]), y = py(points[one + 1]);
        var tipX = px(points[tip]), tipY = py(points[tip + 1]);
        if (points[one + 1] === points[two + 1]) { return [middle(tipX, 1) - tipX, Math.round(y) - y]; }
        if (points[one] === points[two]) { return [Math.round(x) - x, middle(tipY, 1) - tipY]; }
      }
      return [0, 0];
    }
    function finish(fill, line) {
      if (fill) { c.fillStyle = fill; c.fill(); }
      if (line) { c.strokeStyle = line[0]; c.lineWidth = thickness(line[1]); c.stroke(); }
    }
    var draws = {
      save: function (sx, sy, tx, ty) {
        c.save();
        before.push(now);
        now = { sx: now.sx * sx, sy: now.sy * sy, tx: px(tx), ty: py(ty) };
      },
      restore: function () { c.restore(); now = before.pop(); },
      clip: function (x, y, w, h) {
        c.save();
        before.push(now);
        var at = whole(x, y, w, h);
        c.beginPath(); c.rect(at[0], at[1], at[2], at[3]); c.clip();
      },
      fill: function (x, y, w, h, color) { rect(whole(x, y, w, h), color); },
      frame: function (x, y, w, h, line) {
        var at = whole(x, y, w, h), thick = thickness(line[1]);
        c.beginPath(); c.rect(at[0] + thick / 2, at[1] + thick / 2, at[2] - thick, at[3] - thick);
        finish(null, line);
      },
      round: function (x, y, w, h, radius, fill, line) {
        var thick = line ? thickness(line[1]) : 0;
        var left = middle(px(x), thick), top = middle(py(y), thick);
        c.beginPath();
        c.roundRect(left, top, middle(px(x + w), thick) - left, middle(py(y + h), thick) - top, radius * now.sy);
        finish(fill, line);
      },
      ellipse: function (x, y, w, h, fill, line) {
        c.beginPath(); c.ellipse(px(x + w / 2), py(y + h / 2), w / 2 * now.sx, h / 2 * now.sy, 0, 0, 2 * Math.PI);
        finish(fill, line);
      },
      line: function (points, closed, fill, line) {
        // A level or upright line is as sharp as a frame; a slanted one stays where it is.
        var straight = points.length === 4 && line && (points[0] === points[2]) !== (points[1] === points[3]);
        var thick = straight ? thickness(line[1]) : 0, level = straight && points[1] === points[3];
        var shift = closed && !line && points.length === 6 ? sharpen(points) : [0, 0];
        c.beginPath();
        for (var at = 0; at < points.length; at += 2) {
          var x = px(points[at]) + shift[0], y = py(points[at + 1]) + shift[1];
          c.lineTo(straight ? level ? Math.round(x) : middle(x, thick) : x, straight ? level ? middle(y, thick) : Math.round(y) : y);
        }
        if (closed) { c.closePath(); }
        finish(fill, line);
      },
      edge: function (x, y, w, h, inside, near, far, on) {
        var at = whole(x, y, w, h);
        var left = at[0] + inside, top = at[1] + inside, wide = at[2] - 2 * inside, high = at[3] - 2 * inside;
        if (on[1]) { rect([left, top, wide, 1], near); }
        if (on[0]) { rect([left, top, 1, high], near); }
        if (on[3]) { rect([left, top + high - 1, wide, 1], far); }
        if (on[2]) { rect([left + wide - 1, top, 1, high], far); }
      },
      text: function (text, x, base, size, color, key, font) {
        // Letters stand on a whole pixel, as in the page's own text.
        var left = Math.round(px(x)), foot = Math.round(py(base)), high = size * now.sy, stretch = now.sx / now.sy;
        c.font = theme && theme.font && font[0] === OWN ? theme.font(font[1], high * theme.fit) : fontOf(font[0], font[1], high);
        c.fillStyle = color;
        if (Math.abs(stretch - 1) < 0.001) { c.fillText(text, left, foot); }
        else {
          c.save();
          c.transform(stretch, 0, 0, 1, left, foot);
          c.fillText(text, 0, 0);
          c.restore();
        }
        var thick = Math.max(1, Math.round(high / 14));
        function under(from, to, y, thick) {
          var start = Math.round(left + from * now.sx);
          c.fillRect(start, y, Math.round(left + to * now.sx) - start, thick);
        }
        if (key) { under(key[0], key[1], foot + 1, 1); }
        if (font[2] & 1) { under(0, font[3], Math.round(foot + high / 10), thick); }
        if (font[2] & 2) { under(0, font[3], Math.round(foot - high * 0.28), thick); }
      },
      picture: function (id, part, x, y, w, h) {
        var image = pictures.get(id);
        if (!image || !image.complete || !image.naturalWidth) { return; }
        var iw = image.naturalWidth, ih = image.naturalHeight, at = whole(x, y, w, h);
        c.drawImage(image, part[0] * iw, part[1] * ih, part[2] * iw, part[3] * ih, at[0], at[1], at[2], at[3]);
      }
    };
    steps.forEach(function (step) { draws[step[0]].apply(null, step.slice(1)); });
  }

  // AltGr types a character: it is not Ctrl and Alt, as which Windows reports it.
  function typing(event) { return Boolean(event.getModifierState && event.getModifierState("AltGraph")); }
  function shift(event) {
    var chord = !typing(event);
    return (event.shiftKey ? 1 : 0) + (chord && (event.ctrlKey || event.metaKey) ? 2 : 0) + (chord && event.altKey ? 4 : 0);
  }

  // The page's word for each kind of control.
  var ROLES = {
    button: "button", togglebutton: "button", checkbox: "checkbox", radio: "radio", listbox: "listbox", combobox: "combobox",
    group: "group", page: "tabpanel", multipage: "tablist", tabstrip: "tablist", scrollbar: "slider", spinbutton: "spinbutton",
    image: "img"
  };
  // Kinds that a screen reader names by what stands on them; the others have a Label beside them.
  var CAPTIONED = ["button", "togglebutton", "checkbox", "radio", "group", "page"];

  // The words for a control without a caption of its own: the Label before it in the tab order, or
  // the nearest one at its left or above it. Then its tip, and last its name in code.
  function labelOf(control, controls) {
    var x = control.place[0], y = control.place[1], w = control.place[2], h = control.place[3];
    var best = null, least = Infinity;
    controls.forEach(function (label) {
      if (label.role !== "label" || !label.value.trim()) { return; }
      var lx = label.place[0], ly = label.place[1], lw = label.place[2], lh = label.place[3];
      var beside = lx < x && ly < y + h && ly + lh > y, above = ly < y && lx < x + w && lx + lw > x;
      if (!beside && !above) { return; }
      var away = beside ? Math.max(0, x - lx - lw) : Math.max(0, y - ly - lh);
      if (label.tab === control.tab - 1) { away -= 1000; }
      else if (away > 36) { return; }
      if (away < least) { least = away; best = label; }
    });
    return best ? best.value : control.tip || control.name;
  }

  // The canvas is a picture to a screen reader, and an input method needs a text field to write in.
  // So an unseen element stands over each control: it has the page's focus while its control has
  // the form's, and says what the runtime says of the control. It holds no behaviour of its own.
  function openReader(client, send) {
    var layer = document.createElement("div");
    layer.className = "dnacalc-uf-reader";
    style(layer, { position: "absolute", inset: "0", overflow: "hidden", pointerEvents: "none" });
    layer.tabIndex = -1;
    layer.style.outline = "none";
    client.appendChild(layer);
    var shown = new Map(), order = "", focused = "", placing = false, composing = false;

    function style(node, styles) { Object.keys(styles).forEach(function (key) { node.style[key] = styles[key]; }); }
    function mark(node, name, value) {
      if (value === null) { node.removeAttribute(name); }
      else if (node.getAttribute(name) !== String(value)) { node.setAttribute(name, value); }
    }
    function target() { return shown.has(focused) ? shown.get(focused).node : layer; }
    function focus() {
      placing = true;
      target().focus({ preventScroll: true });
      placing = false;
    }

    function make(control) {
      var writes = control.role === "textbox" || control.role === "combobox";
      var node = document.createElement(!writes ? "div" : control.multiLine ? "textarea" : "input");
      node.setAttribute("data-control", control.name);
      node.tabIndex = -1;
      style(node, {
        position: "absolute", boxSizing: "border-box", margin: "0", padding: "1px 3px", border: "0", outline: "none", resize: "none",
        opacity: "0", overflow: "hidden", background: "#ffffff", color: "#000000", font: 8 * ZOOM + "px " + FACE
      });
      if (writes) { node.autocomplete = "off"; node.spellcheck = false; }
      if (ROLES[control.role]) { node.setAttribute("role", ROLES[control.role]); }
      // A screen reader's own ways to press a control and to go to it.
      node.addEventListener("click", function () {
        var place = shown.get(control.name).control.place;
        var at = [Math.round(place[0] + place[2] / 2), Math.round(place[1] + place[3] / 2)];
        send(["mouse", "mousedown", at[0], at[1], 1, 0].join("\t"));
        send(["mouse", "mouseup", at[0], at[1], 1, 0].join("\t"));
      });
      node.addEventListener("focus", function () {
        if (!placing && control.name !== focused) { send("enter\t" + control.name); }
      });
      return { node: node, writes: writes, multiLine: control.multiLine, control: control };
    }

    // Offsets count a line end as two characters in the runtime and as one here.
    function offset(text, at) { return text.slice(0, at).replace(/\r\n/g, "\n").length; }

    function tell(entry, control, controls) {
      var node = entry.node, role = control.role;
      entry.control = control;
      style(node, {
        left: control.place[0] * ZOOM + "px", top: control.place[1] * ZOOM + "px",
        width: control.place[2] * ZOOM + "px", height: control.place[3] * ZOOM + "px"
      });
      mark(node, "aria-disabled", control.enabled ? null : "true");
      if (role === "label") {
        if (node.textContent !== control.value) { node.textContent = control.value; }
        return;
      }
      mark(node, "aria-label", CAPTIONED.indexOf(role) >= 0 ? control.caption || control.tip || control.name : labelOf(control, controls));
      mark(node, "aria-description", control.tip || null);
      if (role === "checkbox" || role === "radio") {
        mark(node, "aria-checked", control.value === "True" ? "true" : control.value === "" && role === "checkbox" ? "mixed" : "false");
      } else if (role === "togglebutton") {
        mark(node, "aria-pressed", control.value === "True" ? "true" : control.value === "" ? "mixed" : "false");
      } else if (role === "scrollbar" || role === "spinbutton") {
        mark(node, "aria-valuenow", control.value);
        mark(node, "aria-valuetext", control.value);
      } else if (role === "listbox" || role === "tabstrip" || role === "multipage") {
        // Only the current row or tab is here, with its place among the others.
        var row = node.firstChild || node.appendChild(document.createElement("div"));
        row.id = row.id || "dnacalc-uf-row-" + (nextRow += 1);
        var any = control.start >= 0 && control.rows > 0;
        mark(row, "role", role === "listbox" ? "option" : "tab");
        mark(row, "aria-selected", any ? "true" : "false");
        mark(row, "aria-setsize", control.rows);
        mark(row, "aria-posinset", any ? control.start + 1 : null);
        mark(row, "aria-hidden", any ? null : "true");
        mark(node, "aria-activedescendant", any ? row.id : null);
        var words = control.chosen || control.value;
        if (row.textContent !== words) { row.textContent = words; }
      } else if (entry.writes) {
        node.readOnly = false;
        if (role === "combobox") { mark(node, "aria-expanded", "false"); }
        write(entry);
      }
    }

    function write(entry) {
      if (composing) { return; }
      var control = entry.control, node = entry.node, box = control.role === "textbox";
      var text = (box ? control.value : control.chosen || control.value);
      var plain = text.replace(/\r\n/g, "\n");
      if (node.value !== plain) { node.value = plain; }
      var start = box ? offset(text, control.start) : plain.length, end = box ? offset(text, control.start + control.length) : start;
      if (node.selectionStart !== start || node.selectionEnd !== end) { node.setSelectionRange(start, end); }
    }

    // The text an input method is still composing shows in the element itself, over the control.
    layer.addEventListener("compositionstart", function (event) {
      composing = true;
      event.target.style.opacity = "1";
    });
    layer.addEventListener("compositionend", function (event) {
      composing = false;
      event.target.style.opacity = "0";
      type(event.data);
      var entry = shown.get(focused);
      if (entry && entry.writes) { write(entry); }
    });
    function type(text) { Array.from(text || "").forEach(function (letter) { send("char\t" + letter); }); }
    function press(code) { ["keydown", "keyup"].forEach(function (kind) { send(["key", kind, code, 0].join("\t")); }); }
    // Text without a key of its own: a phone's keyboard, the emoji panel, dictation.
    layer.addEventListener("beforeinput", function (event) {
      if (composing || event.inputType === "insertCompositionText") { return; }
      event.preventDefault();
      if (event.inputType === "insertText" || event.inputType === "insertReplacementText") { type(event.data); }
      else if (event.inputType === "deleteContentBackward") { press(8); }
      else if (event.inputType === "deleteContentForward") { press(46); }
      else if (event.inputType === "insertLineBreak" || event.inputType === "insertParagraph") { press(13); }
    });

    return {
      layer: layer, focus: focus, type: type,
      describe: function (controls) {
        var holds = layer.contains(document.activeElement);
        var names = new Set();
        var list = controls.filter(function (control) { return control.name; });
        list.sort(function (a, b) { return a.place[1] - b.place[1] || a.place[0] - b.place[0]; });
        list.forEach(function (control) {
          names.add(control.name);
          var entry = shown.get(control.name);
          if (entry && entry.multiLine !== control.multiLine) { entry.node.remove(); entry = null; order = ""; }
          if (!entry) { entry = make(control); shown.set(control.name, entry); }
          tell(entry, control, controls);
        });
        shown.forEach(function (entry, name) {
          if (!names.has(name)) { entry.node.remove(); shown.delete(name); }
        });
        // Moving an element takes the focus from it, so they move only when their order changed.
        var now = Array.from(names).join("\t");
        if (now !== order) {
          order = now;
          placing = true;
          names.forEach(function (name) { layer.appendChild(shown.get(name).node); });
          placing = false;
        }
        var holder = controls.find(function (control) { return control.focused; });
        focused = holder ? holder.name : "";
        if (holds && document.activeElement !== target()) { focus(); }
      }
    };
  }
  var nextRow = 0;

  // The browser's name for each fmMousePointer.
  var POINTERS = {
    2: "crosshair", 3: "text", 6: "nesw-resize", 7: "ns-resize", 8: "nwse-resize", 9: "ew-resize", 10: "n-resize",
    11: "wait", 12: "not-allowed", 13: "progress", 14: "help", 15: "move"
  };

  // A canvas in the window's client area, whose input goes to `send` one turn of the runtime at a time.
  function open(client, label, send) {
    var canvas = document.createElement("canvas");
    canvas.setAttribute("aria-hidden", "true");
    canvas.style.display = "block";
    client.appendChild(canvas);
    var reader = openReader(client, send), keys = reader.layer;
    keys.setAttribute("role", "group");
    keys.setAttribute("aria-label", label);
    var last = null, waiting = null, sentAt = 0;
    // Where the left button is held down, and the clock of its next repeat.
    var held = null, repeats = 0, clock = 0;

    function letGo() {
      clearTimeout(clock);
      held = null;
      repeats = clock = 0;
    }
    ["mouseup", "lostpointercapture"].forEach(function (kind) { canvas.addEventListener(kind, letGo); });

    function mouse(kind, event) {
      var at = [Math.round(event.offsetX / ZOOM), Math.round(event.offsetY / ZOOM)];
      if (held) { held = at; }
      // MSForms' numbers for the buttons: left 1, right 2, middle 4.
      var button = kind === "mousemove" ? event.buttons & 7 : [1, 4, 2][event.button] || 0;
      send(["mouse", kind, at[0], at[1], button, shift(event)].join("\t"));
    }
    function move() {
      var event = waiting;
      waiting = null;
      if (!event) { return; }
      sentAt = performance.now();
      mouse("mousemove", event);
    }
    canvas.addEventListener("pointermove", function (event) {
      var at = Math.round(event.offsetX / ZOOM) + "," + Math.round(event.offsetY / ZOOM);
      if (at === last) { return; }
      last = at;
      if (!waiting) { setTimeout(move, Math.max(0, sentAt + MOVE_EVERY - performance.now())); }
      waiting = event;
    });
    // Outside, so that the control under the pointer hears that it has gone.
    canvas.addEventListener("pointerleave", function () {
      waiting = last = null;
      send("mouse\tmousemove\t-1\t-1\t0\t0");
    });
    canvas.addEventListener("pointerdown", function (event) {
      move();
      canvas.setPointerCapture(event.pointerId);
    });
    ["mousedown", "mouseup"].forEach(function (kind) {
      canvas.addEventListener(kind, function (event) {
        // As in Windows, the second press of a double click comes in place of a mousedown.
        if (kind === "mousedown") {
          event.preventDefault();
          reader.focus();
          if (event.button === 0) { held = [0, 0]; }
        }
        mouse(kind === "mousedown" && event.detail % 2 === 0 ? "dblclick" : kind, event);
      });
    });
    canvas.addEventListener("contextmenu", function (event) { event.preventDefault(); });

    // Keys of an input method, and a dead key: the text they make comes when it is ready.
    function composes(event) { return event.isComposing || event.keyCode === 229 || event.key === "Dead"; }
    keys.addEventListener("keydown", function (event) {
      event.stopPropagation();
      if (composes(event)) { return; }
      var chord = shift(event) & 6;
      // The browser answers this one with `paste`, which carries the text.
      if (chord === 2 && event.key.toLowerCase() === "v" || event.shiftKey && event.key === "Insert") { return; }
      event.preventDefault();
      send(["key", "keydown", event.keyCode, shift(event)].join("\t"));
      if (Array.from(event.key).length === 1 && !chord) { reader.type(event.key); }
    });
    keys.addEventListener("keyup", function (event) {
      event.stopPropagation();
      if (composes(event)) { return; }
      send(["key", "keyup", event.keyCode, shift(event)].join("\t"));
    });
    keys.addEventListener("paste", function (event) {
      event.preventDefault();
      send("clipboard\t" + event.clipboardData.getData("text/plain"));
      send("key\tkeydown\t86\t2");
    });
    reader.focus();

    // The pictures of this form by their number. Each comes once, with the first drawing that has it.
    var pictures = new Map(), shown = null;
    function take(sent) {
      Object.keys(sent || {}).forEach(function (id) {
        var image = new Image();
        image.onload = function () { if (shown) { paint(); } };
        image.src = sent[id];
        pictures.set(id, image);
      });
    }

    return {
      describe: reader.describe,
      // One of the numbers, or a CSS cursor.
      point: function (pointer) { canvas.style.cursor = typeof pointer === "string" ? pointer : POINTERS[pointer] || "default"; },
      // The runtime says so after each turn while the press repeats. The next repeat waits for that, so
      // that they never pile up.
      repeat: function (delay) {
        if (!held || clock) { return; }
        clock = setTimeout(function () {
          clock = 0;
          repeats += 1;
          send(["mouse", "repeat", held[0], held[1], 1, 0].join("\t"));
        }, repeats ? delay : delay * 5);
      },
      draw: function (state) { take(state.pictures); shown = state; paint(); }
    };
    function paint() { show(canvas, shown, pictures, paint); }
  }

  window.__dnacalcCalcForms = { letterWidths: letterWidths, ownWidths: ownWidths, ownLetters: ownLetters, followLetters: followLetters, open: open, show: show };
})();
