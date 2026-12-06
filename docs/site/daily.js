// The puzzle of the day. Every answer comes from docs/fun/daily-puzzles.json (Excel's own answers);
// nothing here computes one. No requests, no tracking, no storage.
(function () {
  var data = JSON.parse(document.getElementById('daily-data').textContent);
  var puzzles = data.puzzles;
  var $ = function (id) { return document.getElementById(id); };
  var EXPLORER = 'https://dnacalc.com/onecalc/';

  function dayNumber(date) { return Math.floor(date.getTime() / 86400000); }
  // Days run through the puzzles in a shuffled order, a new shuffle every len(puzzles) days, so the
  // levels mix (owner 2026-12-07). The key is FNV-1a of "<id>/<cycle>"; a cycle never starts with the
  // puzzle that ended the previous one. tools/site/daily-mail.py repeats this exactly.
  function cycleKey(i, c) { return seed(puzzles[i].id + '/' + c); }
  function rawOrder(c) {
    var o = puzzles.map(function (_, i) { return i; });
    o.sort(function (a, b) { return (cycleKey(a, c) - cycleKey(b, c)) || (a - b); });
    return o;
  }
  function cycleOrder(c) {
    var o = rawOrder(c);
    if (o.length > 2) {
      var before = rawOrder(c - 1);
      if (o[0] === before[before.length - 1]) { var x = o[0]; o[0] = o[1]; o[1] = x; }
    }
    return o;
  }
  function puzzleForDay(day) {
    var n = puzzles.length, c = Math.floor(day / n);
    return cycleOrder(c)[day - c * n];
  }
  // FNV-1a of the id seeds mulberry32; Fisher-Yates over [answer, ...wrong]. tools/site/daily-mail.py
  // repeats this exactly so a mail's guess number g names the same button.
  function seed(id) {
    var h = 0x811c9dc5;
    for (var i = 0; i < id.length; i++) { h ^= id.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
    return h >>> 0;
  }
  function order(p) {
    var items = [p.answer].concat(p.wrong);
    var a = seed(p.id);
    function next() {
      a = (a + 0x6D2B79F5) >>> 0;
      var t = a;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    }
    for (var i = items.length - 1; i > 0; i--) {
      var j = Math.floor(next() * (i + 1));
      var x = items[i]; items[i] = items[j]; items[j] = x;
    }
    return items;
  }
  // The Formula Explorer's link (fxi1 pick 13): the formula, where it came from, and the guess the
  // player made (g=<choice index>) or guess=1 to hold the answer back until they make one.
  function link(p, chosen) {
    var enc = encodeURIComponent(p.formula).replace(/[!'()*]/g, function (c) {
      return '%' + c.charCodeAt(0).toString(16).toUpperCase();
    });
    var tail = chosen === undefined ? '&guess=1' : (chosen >= 0 ? '&g=' + chosen : '');
    return EXPLORER + '#f=' + enc + '&from=daily:' + encodeURIComponent(p.id) + tail;
  }
  function parse() {
    var out = {};
    location.hash.replace(/^#/, '').split('&').forEach(function (kv) {
      var at = kv.indexOf('=');
      if (at > 0) out[kv.slice(0, at)] = decodeURIComponent(kv.slice(at + 1));
    });
    return out;
  }
  // The level and topic in words, as the Formula Explorer's puzzle bar names them
  // (apps/dna-view-explorer/src/daily.rs level_words and topic_words): "Newcomer level · Coercion".
  function capital(text) { return text.charAt(0).toUpperCase() + text.slice(1); }
  function level(tier) { return capital(tier) + ' level'; }
  function find(id) {
    for (var i = 0; i < puzzles.length; i++) if (puzzles[i].id === id) return i;
    return -1;
  }
  function show() {
    var q = {};
    try { q = parse(); } catch (e) { q = {}; }
    var todayIndex = puzzleForDay(dayNumber(new Date()));
    var index = find(q.p);
    if (index < 0) index = todayIndex;
    var p = puzzles[index];
    var choices = order(p);
    var chosen = -1;
    $('daily-meta').textContent = (index === todayIndex ? 'Puzzle of the day' : 'Puzzle') +
      ' · ' + level(p.tier) + ' · ' + capital(p.topic);
    $('daily-formula').textContent = p.formula;
    $('daily-question').textContent = p.question;
    var box = $('daily-choices');
    box.textContent = '';
    choices.forEach(function (text, n) {
      var b = document.createElement('button');
      b.type = 'button';
      b.className = 'daily-choice';
      b.setAttribute('data-choice', String(n));
      b.textContent = text;
      b.addEventListener('click', function () { reveal(n); });
      box.appendChild(b);
    });
    function reveal(n) {
      if (n >= 0) chosen = n;
      var buttons = box.querySelectorAll('button');
      for (var i = 0; i < buttons.length; i++) {
        buttons[i].disabled = true;
        if (choices[i] === p.answer) buttons[i].classList.add('right');
        else if (i === chosen) buttons[i].classList.add('wrong');
      }
      $('daily-verdict').textContent = chosen < 0 ? 'Here is what Excel says.' :
        (choices[chosen] === p.answer ? 'Right.' : 'Not this time.');
      $('daily-answer').textContent = p.answer;
      $('daily-explanation').textContent = p.explanation;
      $('daily-open').href = link(p, chosen);
      $('daily-result').hidden = false;
      $('daily-reveal').hidden = true;
    }
    $('daily-reveal').hidden = false;
    $('daily-reveal').onclick = function () { reveal(-1); };
    $('daily-result').hidden = true;
    var g = q.g === undefined ? NaN : parseInt(q.g, 10);
    if (g >= 0 && g < choices.length) reveal(g);
    if ($('daily-result').hidden) { $('daily-open').href = link(p); }
    // Previous and Next follow the days' order, so Previous from today is yesterday's puzzle.
    var n = puzzles.length, cycle = cycleOrder(Math.floor(dayNumber(new Date()) / n));
    var at = cycle.indexOf(index);
    $('daily-prev').href = '#p=' + puzzles[cycle[(at + n - 1) % n]].id;
    $('daily-next').href = '#p=' + puzzles[cycle[(at + 1) % n]].id;
    $('daily-today').href = '#p=' + puzzles[todayIndex].id;
    $('daily-foot').textContent = 'Answers are Excel ' + data.excel.file_version + ' as recorded on ' +
      data.captured.slice(0, 10) + '. Nothing on this page calculates them.';
  }
  window.addEventListener('hashchange', show);
  show();
})();
