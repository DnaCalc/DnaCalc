// The formula box on Home and Play (fxi1 pick 18). The page shows a formula in a plain textarea and a
// link that opens it in the Formula Explorer. The engine (several MB) loads only when the reader
// first focuses or clicks the box; the app then adopts the box's text and caret and calculates.
(function () {
  var host = document.querySelector("[data-onecalc-box]");
  if (!host) { return; }
  var field = document.getElementById("onecalc-cold");
  var open = document.getElementById("onecalc-box-open");
  function encode(text) {
    var out = "";
    var bytes = new TextEncoder().encode(text);
    for (var i = 0; i < bytes.length; i++) {
      var b = bytes[i];
      var c = String.fromCharCode(b);
      if (/[A-Za-z0-9\-_.~]/.test(c)) { out += c; } else { out += "%" + (b < 16 ? "0" : "") + b.toString(16).toUpperCase(); }
    }
    return out;
  }
  function update() {
    if (open && field) { open.href = "/onecalc/#f=" + encode(field.value); }
  }
  var loaded = false;
  function load() {
    if (loaded) { return; }
    loaded = true;
    var status = document.getElementById("onecalc-cold-status");
    if (status) { status.textContent = "Loading the calculation engine…"; }
    var css = document.createElement("link");
    css.rel = "stylesheet";
    css.href = host.getAttribute("data-app-css");
    document.head.appendChild(css);
    import(host.getAttribute("data-boot")).catch(function (error) {
      if (status) { status.textContent = "The calculation engine did not load (" + error + "). The link still opens your formula."; }
    });
  }
  if (field) {
    field.addEventListener("input", update);
    field.addEventListener("focus", load);
    field.addEventListener("pointerdown", load);
  }
  update();
})();
