// The people of a shared workbook (`dnacalc serve --together`), drawn over the page: who is here, their selections,
// pointers and what they are typing. It only draws and tells: the edits themselves are the workbook's own.
(function () {
  "use strict";
  var room = window.__dnacalcRoom;
  if (!room) { return; }
  // The workbook lives in the server and outlasts this page, so the page's own journal of edits has nothing to bring
  // back: replaying it after a reload would enter old work over everybody's.
  try { ["current", "recovered"].forEach(function (slot) { localStorage.removeItem("dna.journal." + slot); }); } catch { /* no storage */ }
  var you = null, people = [], cards = new Map(), flashes = [];
  var layer, bar, chat, whisper, quiet;

  function make(kind, name, parent) {
    var element = document.createElement(kind);
    element.className = name;
    if (parent) { parent.appendChild(element); }
    return element;
  }
  function put(element, text) { if (element.textContent !== text) { element.textContent = text; } }
  function kept(name) { try { return localStorage.getItem(name); } catch { return null; } }
  function keep(name, value) { try { localStorage.setItem(name, value); } catch { /* a private window */ } }

  // The table under the picture holds the cells of the view, so a cell's place is its own rectangle.
  function grid() { return document.querySelector("[data-dnacalc=grid]"); }
  function cell(name) { var g = grid(); return g && g.querySelector('td[data-cell="' + name + '"]'); }
  function letters(column) {
    var text = "";
    for (; column > 0; column = Math.floor((column - 1) / 26)) { text = String.fromCharCode(65 + (column - 1) % 26) + text; }
    return text;
  }
  function view() {
    var g = grid();
    if (!g) { return null; }
    var box = g.getBoundingClientRect();
    var corner = g.querySelector("thead th, th");
    var head = corner ? corner.getBoundingClientRect() : { width: 0, height: 0 };
    return { left: box.left + head.width, top: box.top + head.height, right: box.left + g.clientWidth, bottom: box.top + g.clientHeight };
  }
  // The part of an area that the table holds, from its first and last cells there.
  function place(area) {
    var all = window.__dnacalcRoomView;
    if (!all) { return null; }
    var top = Math.max(area[0], all[0]), left = Math.max(area[1], all[1]);
    var bottom = Math.min(area[2], all[2]), right = Math.min(area[3], all[3]);
    if (top > bottom || left > right) { return null; }
    var first = cell(letters(left) + top), last = cell(letters(right) + bottom);
    if (!first || !last) { return null; }
    var a = first.getBoundingClientRect(), b = last.getBoundingClientRect();
    return { left: a.left, top: a.top, right: b.right, bottom: b.bottom };
  }
  function drawnCells() {
    var g = grid(), rows = g ? g.querySelectorAll("tbody tr") : [], first = null, last = null;
    for (var i = 0; i < rows.length && !first; i += 1) { first = rows[i].querySelector("td[data-cell]"); }
    for (var j = rows.length - 1; j >= 0 && !last; j -= 1) {
      var cells = rows[j].querySelectorAll("td[data-cell]");
      last = cells[cells.length - 1];
    }
    if (!first || !last) { return null; }
    var from = split(first.dataset.cell), to = split(last.dataset.cell);
    return [from[0], from[1], to[0], to[1]];
  }
  function split(name) {
    var match = /^([A-Z]+)(\d+)$/.exec(name);
    var column = 0;
    for (var i = 0; i < match[1].length; i += 1) { column = column * 26 + match[1].charCodeAt(i) - 64; }
    return [parseInt(match[2], 10), column];
  }
  function sheetNow() {
    var tab = document.querySelector("[data-sheet-tab][aria-current=true]");
    if (tab) { return tab.textContent.trim(); }
    var me = people.find(function (person) { return person.id === you; });
    return me && me.sheet;
  }

  function lay(element, box, clip) {
    if (!box || box.right <= clip.left || box.bottom <= clip.top || box.left >= clip.right || box.top >= clip.bottom) {
      element.hidden = true;
      return false;
    }
    element.hidden = false;
    element.style.transform = "translate(" + (box.left - clip.left) + "px," + (box.top - clip.top) + "px)";
    element.style.width = (box.right - box.left) + "px";
    element.style.height = (box.bottom - box.top) + "px";
    return true;
  }

  function card(person) {
    var held = cards.get(person.id);
    if (!held) {
      var chip = make("button", "together-chip", bar);
      chip.type = "button";
      chip.addEventListener("click", function () {
        if (person.id === you) { rename(); } else { room.send({ go_to: person.id }); }
      });
      held = { chip: chip, areas: [], flag: make("div", "together-flag", layer), typing: make("div", "together-typing", layer),
        pointer: make("div", "together-pointer", layer), said: make("div", "together-said", layer) };
      cards.set(person.id, held);
    }
    held.person = person;
    return held;
  }

  function draw() {
    requestAnimationFrame(draw);
    var clip = view();
    if (!clip || you === null) { return; }
    layer.style.left = clip.left + "px";
    layer.style.top = clip.top + "px";
    layer.style.width = Math.max(0, clip.right - clip.left) + "px";
    layer.style.height = Math.max(0, clip.bottom - clip.top) + "px";
    window.__dnacalcRoomView = drawnCells();
    var sheet = sheetNow();
    cards.forEach(function (held) {
      var person = held.person, mine = person.id === you, here = person.sheet === sheet && !mine;
      while (held.areas.length < (mine ? 0 : person.areas.length)) {
        var area = make("div", "together-area", layer);
        area.style.setProperty("--who", person.colour);
        held.areas.push(area);
      }
      held.areas.forEach(function (element, at) {
        lay(element, here && person.areas[at] ? place(person.areas[at]) : null, clip);
      });
      var at = person.active && split(person.active);
      var box = here && at ? place([at[0], at[1], at[0], at[1]]) : null;
      if (lay(held.flag, box && !person.typing ? { left: box.left, top: box.top - 17, right: box.left + 1, bottom: box.top } : null, clip)) {
        put(held.flag, person.name);
      }
      if (lay(held.typing, box && person.typing ? box : null, clip)) { put(held.typing, person.typing); held.typing.dataset.name = person.name; }
      var spot = null;
      if (here && person.pointer) {
        var target = cell(person.pointer.cell);
        if (target) {
          var r = target.getBoundingClientRect();
          var x = r.left + person.pointer.x * r.width, y = r.top + person.pointer.y * r.height;
          spot = { left: x, top: y, right: x + 18, bottom: y + 18 };
        }
      }
      lay(held.pointer, spot, clip);
      var by = spot || box;
      var saying = mine && at && person.sheet === sheet ? place([at[0], at[1], at[0], at[1]]) : by;
      if (lay(held.said, person.said ? saying && { left: saying.left + 14, top: saying.top + 22, right: saying.left + 15, bottom: saying.top + 23 } : null, clip)) {
        put(held.said, person.said);
      }
    });
    var now = performance.now();
    flashes = flashes.filter(function (flash) {
      if (now > flash.until) { flash.element.remove(); return false; }
      lay(flash.element, flash.sheet === sheet ? place(flash.area) : null, clip);
      return true;
    });
  }

  // What this person types, wherever the draft stands: in the cell or in the formula bar.
  var told = "";
  function tell(message) {
    var text = JSON.stringify(message);
    if (text !== told) { told = text; room.send(message); }
  }
  setInterval(function () {
    var editor = document.querySelector(".dna-inline-editor");
    var field = editor && editor.offsetParent && editor.closest("td") ? editor.querySelector("textarea, input") : null;
    tell({ typing: field && field.value ? field.value : null });
  }, 60);
  var pointer = null, pointed = null;
  document.addEventListener("pointermove", function (event) {
    var over = document.elementsFromPoint(event.clientX, event.clientY).find(function (e) { return e.closest && e.closest("td[data-cell]"); });
    over = over && over.closest("td[data-cell]");
    if (!over) { pointer = null; return; }
    var box = over.getBoundingClientRect();
    pointer = { cell: over.dataset.cell, x: Math.round((event.clientX - box.left) / box.width * 100) / 100, y: Math.round((event.clientY - box.top) / box.height * 100) / 100 };
  }, { passive: true });
  document.documentElement.addEventListener("pointerleave", function () { pointer = null; });
  setInterval(function () {
    var text = JSON.stringify(pointer);
    if (text !== pointed) { pointed = text; room.send({ pointer: pointer }); }
  }, 45);

  function rename() {
    var me = people.find(function (person) { return person.id === you; });
    var held = cards.get(you);
    var field = make("input", "together-name");
    field.value = kept("dna-together-name") || (me && me.name) || "";
    field.maxLength = 24;
    field.setAttribute("aria-label", "Your name");
    held.chip.replaceWith(field);
    field.focus();
    field.select();
    var done = false;
    function end(save) {
      if (done) { return; }
      done = true;
      if (save && field.value.trim()) { keep("dna-together-name", field.value.trim()); room.send({ name: field.value.trim() }); }
      field.replaceWith(held.chip);
    }
    field.addEventListener("keydown", function (event) {
      event.stopPropagation();
      if (event.key === "Enter") { end(true); } else if (event.key === "Escape") { end(false); }
    });
    field.addEventListener("blur", function () { end(true); });
  }

  function start() {
    layer = make("div", "together-layer", document.body);
    layer.setAttribute("aria-hidden", "true");
    bar = make("div", "together-bar", document.body);
    bar.setAttribute("role", "group");
    bar.setAttribute("aria-label", "People in this workbook");
    whisper = make("div", "together-whisper", document.body);
    whisper.setAttribute("role", "status");
    whisper.hidden = true;
    chat = make("input", "together-chat", bar);
    chat.placeholder = "Say something";
    chat.maxLength = 160;
    chat.setAttribute("aria-label", "Say something to everybody here");
    chat.addEventListener("keydown", function (event) {
      event.stopPropagation();
      if (event.key === "Enter" && chat.value.trim()) { room.send({ say: chat.value.trim() }); chat.value = ""; }
      if (event.key === "Escape") { chat.blur(); }
    });
    // The name comes from the address (?name=Ada) or from the last visit.
    var name = new URLSearchParams(location.search).get("name") || kept("dna-together-name");
    room.listen(function (news) {
      if (you !== news.you) {
        you = news.you;
        if (name) { room.send({ name: name }); }
      }
      people = news.people;
      var ids = new Set(people.map(function (person) { return person.id; }));
      cards.forEach(function (held, id) {
        if (ids.has(id)) { return; }
        [held.chip, held.flag, held.typing, held.pointer, held.said].concat(held.areas).forEach(function (element) { element.remove(); });
        cards.delete(id);
      });
      people.forEach(function (person) {
        var held = card(person);
        [held.chip, held.flag, held.typing, held.pointer, held.said].concat(held.areas).forEach(function (element) {
          element.style.setProperty("--who", person.colour);
        });
        put(held.chip, person.name + (person.id === you ? " (you)" : ""));
        held.chip.title = person.id === you ? "Change your name" : person.name + " is at " + person.sheet + "!" + person.active + ". Click to go there.";
      });
      if (news.whisper) {
        put(whisper, news.whisper);
        whisper.hidden = false;
        clearTimeout(quiet);
        quiet = setTimeout(function () { whisper.hidden = true; }, 3500);
      }
      news.edits.forEach(function (edit) {
        if (edit.by === you) { return; }
        var who = people.find(function (person) { return person.id === edit.by; });
        if (!who) { return; }
        edit.cells.slice(0, 60).forEach(function (name) {
          var at = split(name), element = make("div", "together-flash", layer);
          element.style.setProperty("--who", who.colour);
          flashes.push({ element: element, area: [at[0], at[1], at[0], at[1]], sheet: edit.sheet, until: performance.now() + 1200 });
        });
      });
    });
    requestAnimationFrame(draw);
  }
  if (document.body) { start(); } else { document.addEventListener("DOMContentLoaded", start); }
})();
