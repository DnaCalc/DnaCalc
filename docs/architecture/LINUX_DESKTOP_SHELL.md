# DNA Calc desktop on Linux: shell options (dc-icq4.3)

Design note, 2026-11-13. Option B is implemented by dc-icq4.4, option A since 2026-12-24 (dc-icq4.3). Option C remains a proposal.

## Option A as built (2026-12-24)

`dna-calc-desktop` is one program for Windows and Linux. On Linux it needs `--features window`, so that a build of the
whole workspace does not ask for GTK:

```sh
sudo apt install libwebkit2gtk-4.1-dev
cargo xtask app bundle classic-preview --out target/page       # with DNACALC_WEB_PROFILE=dev for a quick one
cargo run -p dna-calc-desktop --features window -- --app --assets target/page
```

- `platform/calc-platform-desktop/src/window/`: `messages.rs` (queue, timers, background work) and `webview.rs` (wry) are
  shared by Linux and the Mac; `gtk/` and `mac/` have the window, the dialogs and HTTP. `shim.js` gives the page WebView2's message
  object, so `desktop-bridge.js` is the same on all three.
- The page's address is `dnacalc://dnacalc.app/`, answered from memory. WebKitGTK treats it as secure.
- `apps/dna-calc-desktop/src/app/com.rs` holds what needs COM (Windows); `no_com.rs` stands in for it elsewhere. COM add-ins
  are refused with a message.
- Office Add-ins (since 2026-12-24, in the Windows program too): `src/office.rs` reads the `.zip`, or the folder of a manifest that
  the person chose, and `calc_skin_host::OfficeAddins`, which the browser's worker uses too, loads it. The functions run in QuickJS,
  with timers, Promises and streaming (`QuickJs::waiting_for_promises`; the tick asks for what has settled). Panes and buttons run in a
  frame of the page as in the browser. Not there: the add-in's dialogs, and its network.
- Settings are in `$XDG_CONFIG_HOME/dnacalc`, the page's own storage in `$XDG_DATA_HOME/dnacalc/webview`.
- Seen working under X11 (Xvfb, openbox, WebKitGTK 4.1 of Ubuntu 24.04): typing and calculating, opening and saving with the system's
  dialogs, the question on closing, a chart, copy and paste with another program, print preview and the system's print
  window, a macro that opens a form. Under Wayland (weston without a screen) it starts and draws; keys and clicks were not
  tried there. Not tried: a real graphics card, input methods, screens of other scales.
- It adapts to the desktop it runs on: the theme and corners of Omarchy, no title bar where windows are tiled
  ([OMARCHY.md](../plan/OMARCHY.md)). `dna-calc --desktop` prints what it found.
- To drive it without a screen: `Xvfb :9 &`, a window manager (`openbox`), `xdotool` for keys, `import -window root` for pictures.

The rest of this note, after the next section, is the reasoning of November.

## A window for each workbook (dc-o1yy3, on every system)

As in Excel, each open workbook has its own window, whoever opened it: a person, a macro or an add-in. A program that was
started by COM or without a window keeps one window, which shows the active workbook, as a browser page does.

- `src/app/window.rs` is one window: its page, its connection to the workbook, its journal. `src/app/windows.rs` runs once per tick:
  it makes the window a workbook lacks, follows the keyboard's focus and `Workbook.Activate`, and takes away the window of a
  workbook that closed. The program's shared part, with the add-ins and the forms, stays in `src/app.rs`.
- `calc_skin_host::OwnWindows` is the list the windows share. A page's File, Open hands the workbook over there.
- The first window is hidden, not destroyed, when its workbook closes before the others: add-ins know the program by its handle.
- `Application.Quit` closes the windows one by one, each with its question. Cancel in any of them keeps the program running.
- Each window's page has a recovery journal under its own number. A locked file `dna-window-N` in the page's folder says that window
  N has changes. If the program is lost the lock goes, and the next start opens that window again with the offer to restore.
  Once the person restored or discarded it, or there is nothing to restore, only new changes bring the window back.
- The journal holds the person's own steps. What macros, add-ins and COM clients changed is in none of them, so two seconds after
  they rest the program gives the page a copy of the workbook, and the journal goes on from there. It makes such a copy at most
  every 20 seconds, less often for a workbook that takes long to write. What changed after the last copy is lost with the program.

## What the Windows shell is today

- **Windows-only pieces.** `platform/calc-platform-desktop/src/lib.rs` compiles the shell
  (`shell`, `webview`, `winhttp`, `dialogs`, `background`) under `#[cfg(windows)]`; its
  `webview2-com` and `windows` dependencies sit under `[target.'cfg(windows)'.dependencies]` in its
  `Cargo.toml`. Only `assets`, `macro_security` and `origin` build on Linux.
- **The shell is skin deep.** `apps/dna-calc-desktop/src/app.rs` (header comment): the page, the
  protocol and `dna_calc_worker::server::Server` are the ones the browser runs; the shell carries
  JSON texts and tile bytes between the page and a `Server` on the STA thread.
- **The page side is one file.** `apps/dna-calc/web/desktop-bridge.js` replaces the page's `Worker`
  with `chrome.webview.postMessage`; framing is `text U+0001 base64(bytes)`, channels per Worker.
- **The page is served in memory.** `WebView::serve_assets` (`webview.rs`) answers
  `https://dnacalc.app/*` from an asset block embedded in the executable
  (`apps/dna-calc-desktop/src/embedded.rs`), or `map_folder` maps a folder.
- **Linux today:** `apps/dna-calc-desktop/src/main.rs` compiles `app`, `embedded`, `engine` and
  `fetch` only under `cfg(windows)`; on Linux only `file_import` and `origin` build.
  `dna-calc-worker` is `portable` and ships a headless `InProcessTransport` (`transport.rs`), so the
  server itself runs natively on Linux (the runner's headless commands use `calc-host` directly;
  `serve` hosts the native worker Server).
- **WebGPU.** The only WebGPU code in the repository is the measurement page
  `apps/dna-calc-desktop/probe/webgpu.html`, run by `dna-calc-desktop --probe`. The page's grid is
  DOM or Canvas2D (`docs/architecture/RENDERER_COMPARISON.md`). "WebGPU-friendly grid from the
  start" is a rule (`review-2026-11/PRO10_PROGRAMME.md` line 53), not yet code. The server already
  delivers tile bytes, which is what a GPU grid wants.

## Add-ins, COM, VBA on Linux (facts)

- **XLL: recompiled ones only.** A Windows `.xll` file is refused. Since the owner's decision of 2026-11-28
  (PORTABLE_EXECUTION.md 11.5) an add-in's source recompiled against our C header loads as an ELF library;
  The app and `dnacalc --addin` load them, in C, C# (Excel-DNA) and Python (xlOil):
  [LINUX_ADDINS.md](LINUX_ADDINS.md).
- **COM and RTD: none.** `calc-com-host` is `native-only` and answers `WM_GETOBJECT` on the shell's
  window chain; `calc-addin-host` modules are `cfg(windows)` (`crates/calc-addin-host/src/lib.rs`).
- **VBA works.** `calc-vba` and `calc-host-vba` are portable or build on Linux; the runner's `run`
  and `--macro-level guarded|unguarded` (`safe` accepted as an alias for `guarded`) execute a file's
  project (tests in `apps/dnacalc/tests/cli.rs`). `guarded` refuses operating-system services; what
  `unguarded` should mean for `Shell`, `Environ` and
  file paths on Linux is open (see Open questions).
- So on Linux every shell option has the same add-in answer: VBA modules and VBA `.xlam` add-ins
  yes through the server; XLL and COM add-ins a typed refusal naming the platform, until `dnacalc`
  loads recompiled ones.

## Options

### A. wry (WebKitGTK) shell

A Linux module in `calc-platform-desktop` (target-gated `wry`/`gtk`, no product dependency, like
the Windows modules), a Linux `app` in `dna-calc-desktop`, and a second carrier in
`desktop-bridge.js` (`window.ipc.postMessage` and an evaluate-script callback instead of
`chrome.webview`; same framing). Assets through wry's custom protocol, replacing `serve_assets`.
- For: closest to Windows; same page, same `Server`, same bridge framing; file dialogs and file
  open natively; no browser needed.
- Against: a dynamically linked desktop executable that needs `libwebkit2gtk-4.1` (Ubuntu 25.10
  offers 2.52.3 by `apt-cache policy`); engine versions differ per distribution, so page behaviour
  varies where WebView2 is one evergreen runtime; Wayland and X11 differences; the static runner
  tarball cannot carry it. See the WebKitGTK measurement below for the capabilities observed on dna-koderbot.
- Not in `Cargo.lock` today (`grep wry Cargo.lock` finds nothing): a new dependency set to vet.

### B. Browser-served local app (`dnacalc serve`)

The runner binary serves the same embedded page on `127.0.0.1:<port>` and bridges a WebSocket to a
native `Server`; the user's own Chrome or Firefox shows it. `apps/dnacalc/src/serve.rs` owns the
listener and native Server channels; `desktop-bridge.js` selects the WebSocket carrier only when
the served page requests it. WebView2 continues to select `chrome.webview`.
- For: stays static (musl) and ships in the tarball; the user's browser brings its own WebGPU,
  fonts and accessibility; no GTK or WebKit dependency; works on any distribution.
- Against: a local server is an attack surface: bind to loopback only, a random token in the URL,
  Origin and Host checks (DNS rebinding), no CORS. Browser download replaces the save dialog;
  native file open goes through the file input or File System Access (Chromium only). The page's
  CSP (`deploy/caddy/headers.caddy`, `connect-src 'self'`) must allow the local socket.
- The hosted web app (`dnacalc.com`, wasm worker) already gives a Linux user the engine in a
  browser. B adds the native worker (threads, speed, local files), not new function.

### C. Native UI, later

A native toolkit (for example wgpu with a text stack) drawing the grid itself from the server's
tile bytes. `dna-strand` and `dna-formula-ui` carry design tokens and the formula UI as portable
code, so the model is shared, but the page's layout, text editing, IME, accessibility and menus
would all be redone: the cost the "skin deep" shell was designed to avoid.
- Revisit when the WebGPU grid exists and measures better than Canvas2D in a browser; the GPU grid
  could then be one renderer for the browser (WebGPU) and native (wgpu). Not before.

## Recommendation

1. **First (done, dc-icq4.1/.2):** the static runner as tarball and `.deb`. It does diff, get, set,
   VBA `run` and save with no GUI.
2. **Implemented (dc-icq4.4):** option B as `dnacalc serve`, because it ships in the static tarball, needs no new
   system libraries and gives a Linux user the full page with the native worker. Size: the server
   and bridge carrier (`desktop-bridge.js` gets a WebSocket carrier beside `chrome.webview`), a
   token and origin policy, and a smoke run of the existing page suite against it.
3. **Then:** option A, if the WebKitGTK measurement says the page and its smoke suite pass on it
   and users want a window rather than a tab. It reuses B's bridge carrier work for the page side.
4. **Later:** option C, only on the WebGPU grid result.
The Linux answer for add-ins stays the typed refusal above, on every option.

## What a Linux user gets first

`apt install ./dnacalc_<version>_amd64.deb` (or the tarball): open an `.xlsx`/`.xlsm`, recalculate,
compare with Excel's cached values, read and write cells, run VBA at `guarded` or `unguarded`, save.
Beside it, the web app in the browser with the wasm worker. No XLL, COM or RTD add-ins.

`dnacalc serve` opens the workbook page over the native worker: visit the URL printed on the
terminal, open files with the browser's file picker, and save to its downloads. Ctrl+C stops the
server. The URL has a fresh 256-bit operating-system random capability in its path on each start;
keep it private. The listener binds only to IPv4 loopback; the port defaults to an available port
(`--port N` overrides it). HTTP checks Host, Origin when present, and cross-site fetch metadata;
WebSocket upgrades require the exact Origin too. No response enables CORS. CSP allows the page's
scripts and its local socket, and the referrer policy withholds the private URL.

The Linux packager builds and embeds the same page block the Windows shell uses. For development:

```sh
cargo xtask app bundle calc --pack target/calc-page.block
DNACALC_CALC_PAGE="$PWD/target/calc-page.block" cargo build -p dnacalc
target/debug/dnacalc serve
```

An everyday build without an embedded page uses `dnacalc serve --assets target/dnacalc-bundle`.
NOW and TODAY sample the runner's UTC clock on open and Calculate Now, through the worker's native
clock hook. Macro security starts Off, as in the browser worker; this change adds no native file, fetch, XLL
or COM services to the Server.

Measured on dna-firehorse, 2026-11-13, against the embedded page with plain `dnacalc serve`:
the existing core smoke suite passed **430/430 cases in Chromium 143.0.7499.4 and 430/430 in
Firefox 157.0**, with zero failures (948.443 s and 670.701 s). The four native serve tests cover
real HTTP/WebSocket refusals for wrong tokens and cross-origin requests, Host validation and
channel/binary framing; all pass. The runner's 16 tests, Linux desktop's four tests and three
JavaScript carrier tests pass. The implementation check passed 328 tests with no failures and
the portable wasm check; Windows all-target xwin checks of desktop and runner and the embedded
musl compile check passed. Windows runtime execution was not measured on this Linux host.

Before and after the browser runs, the two existing captured corpus samples (`dc_10y`, `l3`)
matched **1,548/1,548 formula cells**, with zero mismatches, refusals or missing values, through
the existing verdict path. These are Fast comparisons, not exact-target certification. The smoke
inputs use the Excel differential-fill convention established by dc-qgth; all existing colour,
sorting and saved-file assertions remain in place.

## WebKitGTK measurement (dc-icq4.5)

On dna-koderbot on 2026-11-23, Ubuntu's `webkitgtk-webdriver` package drove the WebKitGTK
4.1 MiniBrowser, version 2.52.6. The session ran on X11 under Xvfb with a private D-Bus
session and software GL. The existing WebGPU probe ran on a secure loopback origin.
Canvas 2D and WebGL 2.0 contexts opened. `navigator.gpu` was absent, so adapter/device
acquisition and the GPU compute and render readbacks were unavailable in this session.

The local content preview built at `7079811a9e96` mounted the grid and reached worker
readiness in 1.258 s. The file input opened the authored `pictures-paint.xlsx` fixture
to the Shapes sheet in 0.222 s. The page recorded zero uncaught errors or promise
rejections. The six existing workbook basics smoke cases passed in 3.334 s, including
formula entry and dependent recalculation. A temporary WebDriver adapter translated
session setup and desktop window sizing. The complete suite still needs WebKit support
for browser-specific viewport, download and print controls.

## Open questions (to measure before building)

- What should `Shell`, `Environ`, `CurDir` and path separators mean in `unguarded` on Linux?
- Does File System Access matter, or is download-and-open enough for the browser route?
- aarch64 Linux: the runner build is x86-64 only so far (dc-icq4.2).
