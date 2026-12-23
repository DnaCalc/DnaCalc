// A form of the CalcForms library in the page. The workbook's runtime decides everything and sends
// the form as a list of drawing steps (calc-vba, calcforms/drawing.rs); this draws them on a canvas
// and sends back the mouse and the keys. Positions are in points.
(function () {
  "use strict";
  var FACE = "Tahoma, \"Segoe UI\", \"DejaVu Sans\", sans-serif";
  var ZOOM = 96 / 72;
  // The shortest time between two reports of a moving mouse, in ms.
  var MOVE_EVERY = 50;

  // The width of each letter, as a part of the font size: the runtime lays text out with them.
  function letterWidths() {
    var canvas = document.createElement("canvas").getContext("2d");
    var size = 1000;
    canvas.font = size + "px " + FACE;
    canvas.fontKerning = "none";
    var letters = {};
    function add(first, last) {
      for (var code = first; code <= last; code++) {
        var letter = String.fromCharCode(code);
        letters[letter] = canvas.measureText(letter).width / size;
      }
    }
    add(0x20, 0x7e); add(0xa0, 0x24f); add(0x370, 0x3ff); add(0x400, 0x45f); add(0x2010, 0x2026); add(0x20a0, 0x20bf);
    var line = canvas.measureText("Hg");
    return {
      ascent: line.fontBoundingBoxAscent / size, descent: line.fontBoundingBoxDescent / size,
      other: canvas.measureText("\u4e00").width / size, letters: letters
    };
  }

  function draw(canvas, steps, scale) {
    var c = canvas.getContext("2d");
    var pixel = 1 / scale;
    c.setTransform(scale, 0, 0, scale, 0, 0);
    c.fontKerning = "none";
    function rect(x, y, w, h, color) { c.fillStyle = color; c.fillRect(x, y, w, h); }
    function finish(fill, line) {
      if (fill) { c.fillStyle = fill; c.fill(); }
      if (line) { c.strokeStyle = line[0]; c.lineWidth = Math.max(line[1], pixel); c.stroke(); }
    }
    var draws = {
      save: function (sx, sy, tx, ty) { c.save(); c.transform(sx, 0, 0, sy, tx, ty); },
      restore: function () { c.restore(); },
      clip: function (x, y, w, h) { c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip(); },
      fill: rect,
      frame: function (x, y, w, h, line) {
        var half = Math.max(line[1], pixel) / 2;
        c.beginPath(); c.rect(x + half, y + half, w - 2 * half, h - 2 * half);
        finish(null, line);
      },
      round: function (x, y, w, h, radius, fill, line) { c.beginPath(); c.roundRect(x, y, w, h, radius); finish(fill, line); },
      ellipse: function (x, y, w, h, fill, line) {
        c.beginPath(); c.ellipse(x + w / 2, y + h / 2, w / 2, h / 2, 0, 0, 2 * Math.PI);
        finish(fill, line);
      },
      line: function (points, closed, fill, line) {
        c.beginPath();
        for (var at = 0; at < points.length; at += 2) { c.lineTo(points[at], points[at + 1]); }
        if (closed) { c.closePath(); }
        finish(fill, line);
      },
      edge: function (x, y, w, h, inside, near, far, on) {
        var p = pixel;
        x += inside * p; y += inside * p; w -= 2 * inside * p; h -= 2 * inside * p;
        if (on[1]) { rect(x, y, w, p, near); }
        if (on[0]) { rect(x, y, p, h, near); }
        if (on[3]) { rect(x, y + h - p, w, p, far); }
        if (on[2]) { rect(x + w - p, y, p, h, far); }
      },
      text: function (text, x, base, size, color, key) {
        c.font = size + "px " + FACE;
        c.fillStyle = color;
        c.fillText(text, x, base);
        if (key) { c.fillRect(x + key[0], base + pixel, key[1] - key[0], pixel); }
      }
    };
    steps.forEach(function (step) { draws[step[0]].apply(null, step.slice(1)); });
  }

  function shift(event) { return (event.shiftKey ? 1 : 0) + (event.ctrlKey ? 2 : 0) + (event.altKey ? 4 : 0); }

  // A canvas in the window's client area, whose input goes to `send` one turn of the runtime at a time.
  function open(client, label, send) {
    var canvas = document.createElement("canvas");
    canvas.tabIndex = 0;
    canvas.setAttribute("role", "application");
    canvas.setAttribute("aria-label", label);
    canvas.style.display = "block";
    canvas.style.outline = "none";
    client.appendChild(canvas);
    var last = null, waiting = null, sentAt = 0;

    function mouse(kind, event) {
      var at = [Math.round(event.offsetX / ZOOM), Math.round(event.offsetY / ZOOM)];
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
    canvas.addEventListener("pointerdown", function (event) {
      move();
      canvas.setPointerCapture(event.pointerId);
    });
    ["mousedown", "mouseup"].forEach(function (kind) {
      canvas.addEventListener(kind, function (event) {
        // As in Windows, the second press of a double click comes in place of a mousedown.
        mouse(kind === "mousedown" && event.detail % 2 === 0 ? "dblclick" : kind, event);
      });
    });
    canvas.addEventListener("contextmenu", function (event) { event.preventDefault(); });

    canvas.addEventListener("keydown", function (event) {
      event.stopPropagation();
      // The browser answers this one with `paste`, which carries the text.
      if (event.ctrlKey && event.key.toLowerCase() === "v" || event.shiftKey && event.key === "Insert") { return; }
      event.preventDefault();
      send(["key", "keydown", event.keyCode, shift(event)].join("\t"));
      if (event.key.length === 1 && !event.ctrlKey && !event.altKey) { send("char\t" + event.key); }
    });
    canvas.addEventListener("keyup", function (event) {
      event.stopPropagation();
      send(["key", "keyup", event.keyCode, shift(event)].join("\t"));
    });
    canvas.addEventListener("paste", function (event) {
      event.preventDefault();
      send("clipboard\t" + event.clipboardData.getData("text/plain"));
      send("key\tkeydown\t86\t2");
    });
    canvas.focus();

    return {
      draw: function (state) {
        var scale = ZOOM * (window.devicePixelRatio || 1);
        var width = Math.round(state.width * scale), height = Math.round(state.height * scale);
        if (canvas.width !== width || canvas.height !== height) {
          canvas.width = width; canvas.height = height;
          canvas.style.width = state.width * ZOOM + "px";
          canvas.style.height = state.height * ZOOM + "px";
        }
        draw(canvas, state.steps, scale);
      }
    };
  }

  window.__dnacalcCalcForms = { letterWidths: letterWidths, open: open };
})();
