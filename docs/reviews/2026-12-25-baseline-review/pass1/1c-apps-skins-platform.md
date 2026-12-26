# Pass 1 — Architecture & Attack Surface Cartography: Cross-Platform Realization, Desktop Platform, Skins, Rendering, Forms Integration & Applications (`1c-apps-skins-platform`)

Scope: **32 crates** in `DnaCalc` (~215 kLOC of Rust across `platform/calc-platform-desktop`, 8 skin/rendering/form crates, 4 desktop/CLI/TUI apps, and 19 Web/WASM/UI/view crates), plus embedded JS/HTML/C# shims.

---

## 1. Crate Inventory, Portability & Dependency DAG

All layering rules in [`tools/xtask/architecture.json`](../../../../tools/xtask/architecture.json) are enforced mechanically by `cargo xtask sweep`. Two hard architectural firewalls govern this layer:
1. **Skin / Page Firewall**: `calc-skin`, `dna-skin-runtime`, `dna-kit`, `dna-shell`, `dna-grid`, `dna-calc-preview`, `dna-terminal`, and all 8 `dna-view-*` crates are forbidden from depending on `calc-doc-model`, `calc-doc`, `calc-engine`, `calc-host`, `calc-skin-host`, `calc-formula-host`, or `calc-chart-render`. Every view crate also forbids `dna-shell` and sibling views; `dna-view-classic` depends **only** on `dna-kit`.
2. **Level-0 (OneCalc) Ceiling**: `dna-onecalc`, `dna-formula-ui`, `dna-view-explorer`, and `dna-onecalc-desktop` are forbidden from reaching `calc-engine`, `calc-host`, `calc-skin-host`, `dna-grid`, or workbook views.
3. **Platform Isolation**: `calc-platform-desktop` is `native-only` and has zero calculation/product dependencies (only `calc-glyphs`, `calc-macro-security`, `calc-surrogate-wire`).

### 1.1 Crate Map

| Layer | Crate | Path | Portability | Size (src) | Key Internal Dependencies |
|---|---|---|---|---|---|
| **Desktop Platform** | `calc-platform-desktop` | `platform/calc-platform-desktop` | `native-only` | 35 files / 6,448 LOC | `calc-glyphs`, `calc-macro-security`, `calc-surrogate-wire` |
| **Skin Wire & Service** | `calc-skin` | `crates/calc-skin` | `portable` | 37 files / 14,670 LOC | `calc-macro-security`, `calc-session-types`, `calc-syntax`, `calc-value` |
| | `calc-skin-host` | `crates/calc-skin-host` | `portable` | 70 files / 28,206 LOC | `calc-skin`, `calc-host`, `calc-doc`, `calc-func`, `calc-formula-host`, `calc-host-vba`, `calc-vba`, `calc-js-host`, `calc-office-js`, `calc-object-model`, `calc-chart-render` |
| **Rendering & Export** | `calc-glyphs` | `crates/calc-glyphs` | `portable` | 4 files / 416 LOC | *(leaf; `skrifa`)* |
| | `calc-grid-draw` | `crates/calc-grid-draw` | `portable` | 12 files / 3,016 LOC | `calc-glyphs`, `calc-skin` *(+ `harfrust`, `krilla`, `resvg`, `skrifa`, `unicode-bidi`)* |
| | `calc-page-export` | `crates/calc-page-export` | `portable` | 1 file / 136 LOC | `calc-func`, `calc-grid-draw`, `calc-host`, `calc-skin`, `calc-skin-host` |
| | `calc-chart-render` | `crates/calc-chart-render` | `portable` | 4 files / 6,756 LOC | `calc-func`, `calc-host`, `calc-value` *(+ `resvg`, `gif`, `jpeg-encoder`)* |
| **Forms Infra** | `calc-form-drawing` | `crates/calc-form-drawing` | `portable` | 2 files / 580 LOC | *(external: `calcforms-pal`)* |
| | `calc-form-pane` | `crates/calc-form-pane` | `native-only` | 4 files / 1,039 LOC | `dna-forms` (`cfg(windows)`), plus `dotnet/` C# shims |
| **Native Apps** | `dna-calc-desktop` | `apps/dna-calc-desktop` | `native-only` | 28 files / 9,482 LOC | `calc-platform-desktop`, `calc-skin-host`, `calc-host`, `calc-addin-host`, `calc-com-host` (Win), `calc-xll-host`, `calc-vba-debug`, `calc-js-host`, `calc-chart-render`, `calc-page-export`, `calc-grid-draw` (Unix) |
| | `dnacalc` | `apps/dnacalc` | `native-only` | 20 files / 6,948 LOC | `calc-platform-desktop`, `calc-skin-host`, `calc-host`, `calc-addin-host`, `calc-office-js`, `calc-page-export`, `calc-chart-render`, `dna-skin-runtime`, `dna-terminal` |
| | `dna-onecalc-desktop` | `apps/dna-onecalc-desktop` | `native-only` | 10 files / 6,998 LOC | `calc-platform-desktop`, `calc-addin-host`, `calc-surrogate-wire`, `calc-xll-host`, `calc-fml`, `calc-vba`, `dna-onecalc` |
| | `dna-terminal` | `apps/dna-terminal` | `native-only` | 12 files / 4,206 LOC | `calc-formula-kernel`, `calc-skin`, `dna-skin-runtime` |
| **Web / WASM Apps** | `dna-calc-preview` | `apps/dna-calc-preview` | `portable` | 4 files / 578 LOC | `calc-skin`, `dna-skin-runtime`, `dna-kit`, `dna-shell`, `dna-grid`, `dna-forms`, all 8 `dna-view-*`, `dna-formula-ui` (wasm32) |
| | `dna-calc-preview-worker` | `apps/dna-calc-preview-worker` | `portable` | 5 files / 2,010 LOC | `calc-skin-host`, `calc-host`, `calc-doc`, `calc-host-vba`, `calc-office-js`, `calc-js-host`, `calc-xll-page`, `calc-vba` (wasm32) |
| | `dna-onecalc` | `apps/dna-onecalc` | `portable` | 8 files / 4,479 LOC | `calc-doc`, `calc-fml`, `calc-formula-host`, `calc-func`, `calc-vba`, `calc-skin`, `dna-formula-ui`, `dna-kit`, `dna-shell`, `dna-view-explorer` |
| **UI Core & SDK** | `dna-strand` | `apps/dna-strand` | `portable` | 8 files / 1,678 LOC | *(leaf design tokens)* |
| | `dna-skin-runtime` | `apps/dna-skin-runtime` | `portable` | 42 files / 20,249 LOC | `calc-skin`, `dna-strand` |
| | `dna-ext-sdk` | `apps/dna-ext-sdk` | `portable` | 4 files / 750 LOC | `calc-skin` *(+ `ed25519-dalek`, `wasmparser`, `zip`)* |
| | `dna-forms` | `apps/dna-forms` | `portable` | 5 files / 3,060 LOC | `calc-form-drawing`, `dna-skin-runtime`, `calcforms-*`, `calcvba-*` |
| | `dna-formula-ui` | `apps/dna-formula-ui` | `portable` | 9 files / 4,433 LOC | `calc-fml`, `calc-formula-kernel`, `calc-func`, `calc-skin` |
| | `dna-kit` | `apps/dna-kit` | `portable` | 141 files / 40,072 LOC | `calc-catalogue`, `calc-skin`, `dna-ext-sdk`, `dna-forms`, `dna-skin-runtime` |
| | `dna-shell` | `apps/dna-shell` | `portable` | 26 files / 8,011 LOC | `calc-skin`, `dna-forms`, `dna-kit`, `dna-skin-runtime` |
| | `dna-grid` | `apps/dna-grid` | `portable` | 80 files / 27,175 LOC | `calc-glyphs`, `calc-skin`, `dna-forms`, `dna-formula-ui`, `dna-kit`, `dna-skin-runtime`, `dna-strand` |
| **Views (8)** | `dna-view-classic` | `apps/dna-view-classic` | `portable` | 1 file / 26 LOC | `dna-kit` *(pure composition)* |
| | `dna-view-inspector` | `apps/dna-view-inspector` | `portable` | 8 files / 3,652 LOC | `calc-skin`, `dna-kit` |
| | `dna-view-notebook` | `apps/dna-view-notebook` | `portable` | 10 files / 4,413 LOC | `calc-skin`, `dna-formula-ui`, `dna-kit` *(+ `pulldown-cmark`)* |
| | `dna-view-app` | `apps/dna-view-app` | `portable` | 6 files / 2,407 LOC | `calc-skin`, `dna-grid`, `dna-kit` |
| | `dna-view-custom` | `apps/dna-view-custom` | `portable` | 1 file / 121 LOC | `calc-skin`, `dna-kit` |
| | `dna-view-map` | `apps/dna-view-map` | `portable` | 6 files / 2,792 LOC | `calc-skin`, `dna-grid`, `dna-kit` |
| | `dna-view-board` | `apps/dna-view-board` | `portable` | 3 files / 1,003 LOC | `calc-skin`, `dna-kit` |
| | `dna-view-explorer` | `apps/dna-view-explorer` | `portable` | 11 files / 4,735 LOC | `calc-formula-kernel`, `calc-skin`, `dna-formula-ui`, `dna-kit`, `dna-skin-runtime` |

### 1.2 Cross-Platform Realizations & Transport Topologies

```
                    ┌──────────────────────────────────────────────────────────┐
                    │         Same Leptos/WASM Page (dna-calc-preview)         │
                    │  dna-shell + dna-kit + dna-grid + dna-forms + 8 views    │
                    └───────┬───────────────────────┬────────────────────┬─────┘
                            │                       │                    │
       ┌────────────────────▼───┐     ┌─────────────▼──────────┐   ┌─────▼──────────────────┐
       │ Browser (Pure WASM)    │     │ Desktop WebView        │   │ Local Loopback Browser │
       │ Web Worker             │     │ desktop-bridge.js      │   │ dnacalc serve          │
       │ dna-calc-preview-worker│     │ window.Worker shim     │   │ HTTP + WebSocket       │
       │ + sandboxed Office     │     │ (text\u0001base64)     │   │ 127.0.0.1 + 256-bit    │
       │   iframe + ext Worker  │     └───────┬────────────────┘   │ capability URL prefix  │
       └────────────┬───────────┘             │                    └─────┬──────────────────┘
                    │              ┌──────────┴──────────┐               │
                    │        ┌─────▼─────┐         ┌─────▼──────┐        │
                    │        │ Windows   │         │ Linux/macOS│        │
                    │        │ WebView2  │         │ wry +      │        │
                    │        │ + Win32   │         │ WebKitGTK/ │        │
                    │        │ XLMAIN>   │         │ WKWebView  │        │
                    │        │ XLDESK>   │         │ + shim.js  │        │
                    │        │ EXCEL7    │         │ dnacalc:// │        │
                    │        └─────┬─────┘         └─────┬──────┘        │
                    │              └──────────┬──────────┘               │
                    │                         ▼                          │
                    │            ┌────────────────────────┐              │
                    │            │ dna-calc-desktop       │              │
                    │            │ SkinCarrier + STA loop │              │
                    │            │ + AddinHost/COM/RTD/   │              │
                    │            │   XLL/TaskPane/Loopback│              │
                    │            │   AgentDoor/VBA Debug  │              │
                    │            └────────────┬───────────┘              │
                    ▼                         ▼                          ▼
              ┌─────────────────────────────────────────────────────────────────┐
              │             calc-skin (Level-1 Wire Protocol, schema=1)         │
              │             calc-skin-host (SkinHost, WireSession, MCP Agent)   │
              └───────────────────────────────┬─────────────────────────────────┘
                                              │
         ┌────────────────────────────────────┼──────────────────────────────────┐
         ▼                                    ▼                                  ▼
  dna-terminal (TUI)                  dnacalc CLI (batch/run)         dna-onecalc / -desktop
  crossterm + ratatui                 Linux Landlock+seccomp          Level-0 Formula Explorer
  via calc-skin only                  --sandbox mode                  optional Win32 Surrogate
```

Key realization details:
- **Windows Desktop (`dna-calc-desktop`, `dna-onecalc-desktop`)**: STA COM thread hosting the Excel-compatible `XLMAIN > XLDESK > EXCEL7` Win32 window chain (`calc-platform-desktop/src/shell.rs:160`), WebView2 (`src/webview.rs`), `https://dnacalc.app/` virtual host or in-memory `DNAPAGE1` `Assets` (`src/assets.rs`), native GDI ClearType glyph rasterizer (`src/characters.rs`), ActiveX `TaskPane` via `atl.dll` (`src/task_pane.rs`), WinHTTP (`src/winhttp.rs`), `MdCallBack12` XLL callback export (`apps/dna-calc-desktop/src/main.rs:61`, `apps/dna-onecalc-desktop/src/main.rs:14`), and optional out-of-process Job-Object add-in surrogate in OneCalc (`platform/calc-platform-desktop/src/surrogate.rs`, `apps/dna-onecalc-desktop/src/surrogate.rs`).
- **Linux & macOS Desktop (`dna-calc-desktop --features window`)**: `wry` wrapping WebKitGTK 4.1 (`window/gtk/*`) or WKWebView (`window/mac/*`), custom scheme `dnacalc://dnacalc.app/` (`window/webview.rs:21`), JS bridge shim `window/shim.js` mapping `window.ipc.postMessage` + `__dnacalcPost(...)` to WebView2's `window.chrome.webview` shape, libsoup3 (`window/gtk/http.rs`) / NSURLSession (`window/mac/http.rs`), and fontdb+skrifa glyph drawing.
- **Browser Loopback Server (`dnacalc serve`)**: `127.0.0.1:<port>` HTTP/1.1 + WebSocket server (`apps/dnacalc/src/serve.rs`) with per-run 256-bit capability token prefix, serving embedded/directory assets + `/office-addon/<token>/` sandboxed Office Add-in frames + `/agent/<token>` MCP HTTP endpoint, relaying WebSocket frames to a dedicated 256 MiB-stack owner thread.
- **Pure Browser WASM (`dna-calc-preview` + `dna-calc-preview-worker`, `dna-onecalc`)**: Leptos UI on main thread communicating with a WASM Web Worker hosting `SkinHost` (+ VBA, JS host, WASM XLLs, virtual granted files), sandboxed `office-frame.html` iframes for Office Add-ins, and dedicated ephemeral Web Workers for Ed25519-signed WASM UI extensions (`dna-ext-sdk`).
- **CLI & TUI (`dnacalc`, `dna-terminal`)**: Batch runner with Linux Landlock ABI 6 + seccomp BPF `--sandbox` (`apps/dnacalc/src/sandbox.rs`), and a pure `calc-skin`-speaking terminal UI (`apps/dna-terminal`) using `crossterm`/`ratatui`.
- **CalcForms Integration**: `apps/dna-forms` embeds a precompiled CalcVBA bytecode image (`forms.image`) executed inside the `calcvba` interpreter (`apps/dna-forms/src/runtime.rs:181-199`); `crates/calc-form-pane` wraps that form board into an ActiveX/OLE COM DLL (`CalcFormsPaneCreate`, `CalcFormsPaneShow`) for hosting inside real Excel custom task panes.

---

## 2. External I/O & Trust Boundaries

| Boundary | Exact Location(s) | Exposure / Caller | Key Security Controls & Gaps |
|---|---|---|---|
| **WebView2 IPC & Navigation (Windows)** | `DnaCalc/platform/calc-platform-desktop/src/webview.rs:307-332,350-483` | Page JS ↔ Native STA host | **CRITICAL GAP**: `on_message` (`:453-472`) does **not** verify `args.Source()` / origin, and `webview.rs` wires **no** `NavigationStarting` or `NewWindowRequested` handler — contradicting `page_origin.rs:1-3`. `map_folder` (`:358`) uses `HOST_RESOURCE_ACCESS_KIND_ALLOW`. |
| **wry IPC & Navigation (Linux/macOS)** | `DnaCalc/platform/calc-platform-desktop/src/window/webview.rs:147-226`, `window/shim.js:1-25` | Page JS ↔ Native host | Verifies `page_origin(&request.uri()) == own` (`:178`) and hooks navigation (`:207-221`). However, `post()` (`:155`) calls `evaluate_script("__dnacalcPost(...)")`; `with_download_started_handler` (`:191-197`) returns `true` even if `proposed_name` is `None`; `Navigation::Cancel` permits `about:` and `blob:` (`:214`). |
| **WebView2 DevTools (`--debug-port`)** | `DnaCalc/apps/dna-calc-desktop/src/app.rs:855-859` | Local processes / any browser tab | Passes `--remote-debugging-port={port} --remote-allow-origins=*`, permitting cross-origin CDP takeover when flag is enabled. |
| **Loopback MCP Agent Door** | `DnaCalc/platform/calc-platform-desktop/src/loopback.rs:85-226`, `apps/dna-calc-desktop/src/agent_door.rs:34-85`, `apps/dnacalc/src/serve/agent.rs:12-27`, `crates/calc-skin-host/src/agent/{protocol,tools}.rs` | Local AI agents (MCP JSON-RPC 2.0) | Loopback-only (`127.0.0.1:0`), 256-bit `getrandom` URL token, rejects `Origin`/`Sec-Fetch-Site`/wrong `Host`/`Transfer-Encoding`/non-JSON, caps `MAX_HEADER = 16 KiB`, `MAX_BODY = 1 MiB`, `MOST_AT_ONCE = 32`. Tools cannot commit edits directly (`propose_changes` stages cards). |
| **`dnacalc serve` HTTP + WS Server** | `DnaCalc/apps/dnacalc/src/serve.rs:174-420` | Local browser | Loopback + 256-bit capability token + strict `Host`/`Origin`/`Sec-Fetch-Site` + CSP. **GAPS**: spawns 256 MiB-stack OS thread per TCP connection with **no connection cap** (`:35, :238-248`); WebSocket has `max_message_size(None).max_frame_size(None)` (`:414-416`). |
| **Office Add-in Sandboxed Iframe** | `DnaCalc/apps/dna-calc-preview/web/office-frame.html:1-88`, `apps/dna-kit/src/office_panes.rs:150-217`, `apps/dnacalc/src/office_page.rs:180-226` | Untrusted Office Add-in HTML/JS | Mounted with `sandbox="allow-scripts allow-forms"` (opaque origin, no `allow-same-origin`). **CHECK**: `office-frame.html:83-85` uses `document.open(); document.write(...)` — verify whether `<meta http-equiv="Content-Security-Policy">` (`:5`) survives `document.open()` when no HTTP CSP header is present (desktop/static builds). |
| **Signed WASM UI Extensions** | `DnaCalc/apps/dna-ext-sdk/src/lib.rs:260-455`, `worker.rs:48-214` | Third-party `.zip` extensions | Enforces stored-only 3-entry ZIP, Ed25519 `verify_strict`, `wasmparser` check (no imports, no start fn, 1 unshared 32-bit memory ≤ 32 MiB, no `TableGrow`), isolated Worker with 5 s timeout, bounded `RenderTree` + slot-scoped `Intent`s. |
| **Formula Outbound HTTP (`WEBSERVICE`/`IMAGE`)** | `DnaCalc/platform/calc-platform-desktop/src/winhttp.rs:69-168`, `window/mac/http.rs:52-86`, `window/gtk/http.rs:21-44`, `apps/dna-calc-desktop/src/fetch.rs:36-52` | Workbook formulas (gated by `FormulaPolicy`) | **GAPS**: (1) `ThreadedFetch::begin` (`fetch.rs:40`) spawns unbounded OS threads (`background.rs:43`); (2) `winhttp.rs:146` calls `body.resize(at + available, 0)` **before** checking `MOST_BODY` (`:158`); (3) `mac/http.rs:75-76` buffers entire `NSData` + `to_vec()` **before** checking `MOST_BODY`; (4) no transport-level SSRF block against loopback/RFC1918/metadata IPs (relies on `FormulaPolicy`). |
| **Formula Local File Import (`IMPORTCSV`/`IMPORTTEXT`)** | `DnaCalc/apps/dna-calc-desktop/src/file_import.rs:14-62` | Workbook formulas (gated by `FormulaPolicy`) | Blocks UNC/device paths & Win32 reserved names (`CON`, `NUL`, `COM1`..), caps at 32 MiB. **GAPS**: TOCTOU between `metadata()` (`:20`) and `File::open()` (`:25`); symlinks followed; on Linux `/proc/self/environ` has `is_file()==true` and `len()==0` and passes `local_path()`. |
| **OS URL / Shell Launch** | `DnaCalc/platform/calc-platform-desktop/src/dialogs.rs:202-215`, `window/gtk/dialogs.rs:172`, `window/mac/dialogs.rs:97` | Hyperlinks / missing runtime prompt | `dialogs::open_url` calls `ShellExecuteW(..., "open", url, ...)` with **no scheme allowlist** inside `open_url` itself (relies wholly on callers). |
| **Native ActiveX Task Panes** | `DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:63-136`, `apps/dna-calc-desktop/src/app/native_panes.rs:91-97` | COM add-ins (`ICTPFactory`) | Instantiates in-process COM controls via `CLSIDFromString`/`CLSIDFromProgID` + `CoCreateInstance(..., CLSCTX_INPROC_SERVER)` hosted in `atl.dll`. Filtering (`Shell.Explorer.2`) lives upstream in `calc-com-host`. |
| **File Open / Save & MOTW** | `DnaCalc/platform/calc-platform-desktop/src/origin.rs:20-130`, `apps/dna-calc-desktop/src/app/files.rs:145-225` | User dialogs / CLI `--open` | Reads `:Zone.Identifier` ADS (bounded 16 KiB) + UNC check. `write_replacing` (`files.rs:216-225`) writes to predictable `<path>.dnacalc-saving` (symlink-following risk in shared dirs). |
| **Linux CLI Sandbox (`--sandbox`)** | `DnaCalc/apps/dnacalc/src/sandbox.rs:99-270`, `apps/dnacalc/src/lib.rs:345-383` | `dnacalc run --sandbox` | Closes FDs ≥ 3 (`SYS_close_range`), installs Landlock ABI 6 (FS + TCP + signal/abstract-unix scope), `PR_SET_NO_NEW_PRIVS`, seccomp BPF denying `SYS_socket` & `SYS_io_uring_setup` (kills non-native `AUDIT_ARCH`). Fail-closed in `lib.rs:346`. Pass 2 should verify remaining syscalls (`socketpair`, `userfaultfd`, etc.). |
| **Glyph HTTP/Protocol Endpoint** | `DnaCalc/crates/calc-glyphs/src/set.rs:83-94`, `platform/calc-platform-desktop/src/characters.rs:141-149`, `apps/dnacalc/src/serve.rs:372-378` | Page `/characters?...` | `Wanted::parse` bounds `size <= 600`, `of.len() <= 512`, `family < 64` chars; however `size=600` × 512 chars allocates a ~29.3 MiB GDI DIB (`3024 × 2424 × 4`) and scans ~15 GB of pixels synchronously per request. |
| **TUI Terminal Output** | `DnaCalc/apps/dna-terminal/src/terminal.rs:82-110`, `window.rs:356-360` | Workbook names / cell text | Cell text strips control chars (`cells.rs:61`), **but** `window.title()` (`window.rs:358`) emits raw `book.name` to `SetTitle` (`terminal.rs:85`) without stripping control/ESC bytes → **terminal escape injection**. |
| **HTML / SVG DOM Sinks** | `DnaCalc/apps/dna-grid/src/rows.rs:394-419`, `apps/dna-formula-ui/src/clipboard.rs:584-608`, `apps/dna-formula-ui/src/style.rs:52`, `apps/dna-kit/src/command_bar.rs:902-932` | Workbook cells / clipboard / ribbon | `dna-grid/src/rows.rs:399` parses raw HTML via `<template>.set_inner_html` and **inserts resulting nodes directly into live DOM** (`:417`) — any unescaped cell/style/hyperlink string = DOM XSS inside privileged desktop/browser page. `command_bar.rs:904` interpolates `id` unescaped into CSS `query_selector`. `dna-view-notebook/src/markdown.rs:85` safely renders raw Markdown HTML as plain text. |

---

## 3. Complete `unsafe` Inventory (Production vs. Test)

Total production `unsafe` occurrences across all 32 crates: **286** (concentrated in 4 crates; all portable UI/skin/rendering crates have **0** `unsafe`).

| Crate / File | Prod `unsafe` | Test `unsafe` | Exact Lines & Nature of Operations |
|---|---:|---:|---|
| **`platform/calc-platform-desktop`** | **188** | **14** | |
| `src/shell.rs` | 48 | 4 | Win32 STA `CoInitializeEx`/`CoUninitialize` (`:145,187,221,465`), WndProcs `window`/`chain_window` (`:78-123` — **no `catch_unwind`**), `GWLP_USERDATA` raw `*const Slot` (`:80,90,236-237,460-461`), `RegisterClassW`/`CreateWindowExW`/`DestroyWindow` (`:178-218,464`), arbitrary `usize as HWND` public fns (`:360,365,370,382`), `PeekMessageW`/`DispatchMessageW`/`PostThreadMessageW` (`:406-447`). |
| `src/webview.rs` | 42 | 9 | WebView2 COM calls (`CreateCoreWebView2EnvironmentWithOptions` `:63`, `CreateCoreWebView2Controller` `:93`, `SetBounds` `:255`, `add_PermissionRequested` `:311`, `SetVirtualHostNameToFolderMapping` `:358`, `add_WebResourceRequested` `:385`, `add_WebMessageReceived` `:458`, `PostWebMessageAsString` `:481`, `add_DownloadStarting` `:499,542`, `controller.Close` `:594`), `ThreadTimer` (`:656-712`), `GetMessageW` loop (`:735-755`). |
| `src/task_pane.rs` | 21 | 0 | `SetThreadDpiAwarenessContext` (`:53,59`), `LoadLibraryExW(w!("atl.dll"), ..., LOAD_LIBRARY_SEARCH_SYSTEM32)` + `GetProcAddress` + `mem::transmute` (`:64-78` — missing `atl.is_null()` check), `CLSIDFromString`/`CLSIDFromProgID`/`CoCreateInstance` (`:88-93`), `CreateWindowExW`/`DestroyWindow` (`:96-119,170`), `IUnknown::from_raw` (`:133`), `SendMessageW(WM_FORWARDMSG)` (`:199`). |
| `src/startup_paint.rs` | 12 | 0 | `add_WebMessageReceived`/`NavigateToString`/`remove_WebMessageReceived` (`:72,83-88`), `GetThreadDesktop`/`GetUserObjectInformationW` (`:134-143`), `ClientToScreen`/`WindowFromPoint`/`GetDC`/`GetPixel`/`ReleaseDC` (`:166-185`). |
| `src/dialogs.rs` | 11 | 0 | `GetOpenFileNameW`/`GetSaveFileNameW` (`:92-98`), `MessageBoxW` (`:134`), `SetWindowsHookExW(WH_CBT)`/`UnhookWindowsHookEx`/`CallNextHookEx` (`:160-198`), `ShellExecuteW` (`:205-214`). |
| `src/surrogate.rs` | 11 | 0 | `GetStdHandle`/`SetStdHandle`/`File::from_raw_handle` (`:120,125,132`), `CreateJobObjectW`/`SetInformationJobObject`/`AssignProcessToJobObject`/`TerminateJobObject`/`CloseHandle` (`:379,387,390,401,416,424,429,452`). |
| `src/window/mac/shell.rs` | 10 | 0 | `objc2::define_class!` `Delegate` (`NSWindowDelegate`, `NSApplicationDelegate`, `:61-94`), `msg_send![super(delegate), init]` (`:110`), `NSWindow::initWithContentRect...` (`:119-125`), `menu.addItemWithTitle...` (`:180`). |
| `src/window/mac/http.rs` | 8 | 0 | `define_class! NoRedirect` (`NSURLSessionTaskDelegate` `:31-48`), `NSURLSession` + `RcBlock` raw pointer `as_ref()` (`:64-81`). |
| `src/characters.rs` | 6 | 0 | `SystemParametersInfoW` (`:25`), `CreateCompatibleDC`/`CreateDIBSection`/`CreateFontW` (`:47-71`), `GetCharWidth32W`/`GetTextExtentPoint32W` (`:78-86`), `ExtTextOutW`/`GdiFlush`/`slice::from_raw_parts` (`:96-100`), `GetOutlineTextMetricsW` (`:112-117`), `DeleteDC`/`DeleteObject` (`:132-136`). |
| `src/lib.rs` | 4 | 0 | `GetLocalTime` (`:125`), `libc::localtime_r` (`:152`), `GetLogicalProcessorInformation` (`:165,173`). |
| `src/timer_watch.rs` | 4 | 1 | `probe_ticked` `extern "system"` (`:19`), `SetTimer`/`KillTimer` (`:36,42,145`). |
| `src/background.rs` | 2 | 0 | `GetCurrentThreadId` (`:34`), `PostThreadMessageW` (`:46`). |
| `src/origin.rs` | 2 | 0 | `OsStr::from_encoded_bytes_unchecked` (`:56-58`, stripping `::$DATA`/`$DATA`). |
| `src/winhttp.rs` | 2 | 0 | `WinHttpCloseHandle` (`:28`), `WinHttpOpen`..`WinHttpReadData` (`:71-167`). |
| `src/window/mac/mod.rs` | 2 | 0 | `NSDefaultRunLoopMode` (`:26`), `CFRunLoop`/timer creation (`:61`). |
| `src/window/mac/view.rs` | 1 | 0 | `WindowHandle::borrow_raw` (`:13`). |
| `src/window/gtk/shell.rs` | 1 | 0 | `self.window.destroy()` (`:119`). |
| `src/window/gtk/dialogs.rs` | 1 | 0 | `dialog.destroy()` (`:158`). |
| **`crates/calc-form-pane`** | **83** | **0** | |
| `src/window.rs` | 47 | 0 | Win32 child window WndProc `procedure` (`:484-508`, `GWLP_USERDATA` raw `Rc<Pane>` refcount dance, guarded by `catch_unwind` `:506`), GDI `BeginPaint`/`StretchDIBits`/`FillRect`/`EndPaint` (`:316-371`), mouse/focus/timer Win32 calls (`:245-426`). |
| `src/control.rs` | 27 | 0 | ActiveX COM `#[implement(...)]` (`:77`), `IOleInPlaceSite`/`IOleClientSite`/`IOleInPlaceFrame`/`IOleAdviseHolder` calls (`:48-248`), `CoTaskMemAlloc` + `copy_from_nonoverlapping` (`:219-223`), raw `*const`/`*mut` pointer derefs (`:117,227,284,296,321,363`). |
| `src/lib.rs` | 9 | 0 | `#[unsafe(no_mangle)] pub unsafe extern "system" fn CalcFormsPaneCreate` (`:30-43`) & `CalcFormsPaneShow` (`:50-67`) — both guarded by `catch_unwind`, writing raw `IUnknown` / `BSTR` out-params. |
| **`apps/dnacalc`** | **12** | **3** | |
| `src/sandbox.rs` | 9 | 0 | Raw Linux syscalls: `SYS_landlock_create_ruleset` (`:101,147`), `SYS_close_range` (`:134`), `OwnedFd::from_raw_fd` (`:162`), `SYS_landlock_add_rule` (`:174`), `prctl(PR_SET_NO_NEW_PRIVS)` (`:192`), `SYS_landlock_restrict_self` (`:201`), `SYS_seccomp` (`:234`), `unsafe fn prepare` (`:251`). |
| `src/lib.rs` + `src/main.rs` | 3 | 0 | `pub unsafe fn run_process` (`lib.rs:360,363`, `main.rs:5`). |
| **`apps/dna-calc-desktop`** | **3** | **5** | `#[unsafe(no_mangle)] pub unsafe extern "system" fn MdCallBack12` (`src/main.rs:61-69`); 5 `set_var` in `addins_tests.rs`. |
| **`apps/dna-onecalc-desktop`** | **3** | **0** | `#[unsafe(no_mangle)] pub unsafe extern "system" fn MdCallBack12` (`src/main.rs:14-22`). |
| **`apps/dna-ext-sdk`** | **3** | **0** | 3 `#[unsafe(no_mangle)] extern "C"` WASM guest exports (`dna_alloc`, `dna_render`, `dna_output_len`) in `src/bin/dna-live-tree.rs:14,22,41`. |

*(Note: `apps/dnacalc/src/serve.rs:263`, `office_page.rs:220-221`, and `dna-calc-preview/web/office-frame.html:5` match the word `unsafe` only in CSP directives `'wasm-unsafe-eval'` / `'unsafe-inline'`.)*

---

## 4. State Complexity, Interior Mutability, Concurrency & Lifecycle (`Drop`)

### 4.1 High-Density Interior Mutability & Re-entrancy Hotspots
- **`apps/dna-calc-desktop/src/app.rs`** (22 sites) & **`app/com.rs`** (18 sites): Single STA thread juggling nested Win32 message pumps (`pump_window_messages` during VBA break mode, `wait_pump` during `Application.Wait`, modal `dialogs::message` during add-in `MsgBox`, COM incoming calls, and WebView2 callbacks).
  - **Re-entrancy panic hotspot**: `app.rs:797` calls `self.skin.borrow().tick(...)` (panicking borrow) whereas `app.rs:425,454` use `self.skin.try_borrow()`. Similarly `app.rs:602,608,612,641,668,675,676` use panicking `borrow()`/`borrow_mut()`.
  - **Unbounded queue**: `break_held: RefCell<VecDeque<String>>` (`app.rs:248,467,526,549`) accumulates arbitrary page messages while VBA/add-ins hold the thread.
  - **Non-RAII thread-locals**: `HOLDING` / `ASKING` (`app.rs:290-330`) reset manually after `pump_window_messages()` / `dialogs::message()` — a panic or early unwind leaves them stuck `true`.
  - **Unbounded extra channels**: `carrier.rs:178,223` (`open_extra`) inserts into `BTreeMap<u32, WireSession>` with no maximum channel cap.
- **`apps/dna-kit/src/session.rs`** (47 sites): Central reactive Leptos/WASM client session state bridging Web Worker / WebView messages, signals, pending requests, tile caches, and surface lifecycles.
- **`crates/calc-skin-host/src/lib.rs`** (19 sites) + **`office_panes.rs`** (9) + **`waiting_macro.rs`** (8) + **`addins.rs`** (7) + **`addin_macros.rs`** (7): `RefCell<State>` shared across `SkinHost`, `Connection`, `WindowSession`, MCP agent calls, and re-entrant VBA macro pause/resume (`waiting_macro.rs`).
- **`platform/calc-platform-desktop/src/window/webview.rs`** (21 `RefCell` fields): Deferred builder state moved into `wry::WebView` on first `navigate()`.
- **`apps/dna-terminal/src/window.rs`** (15 sites): `RefCell`-based TUI state machine + `calc-skin` client.
- **`apps/dna-calc-preview-worker/src/lib.rs`** (14 sites): `RefCell`s for `VbaAddins`, `OfficeAddins`, `XllAddins`, `MessageLink` inside WASM worker.
- **`apps/dna-onecalc-desktop/src/surrogate.rs`** (12 sites) & **`app.rs`** (11 sites): Bidirectional synchronous-RPC-with-nested-callbacks over `calc-surrogate-wire` pipes (`std::thread::spawn` at `surrogate.rs:1004`).

### 4.2 Custom `Drop` Inventory (28 Production + Test `Drop`s)
Critical lifecycle cleanups to verify for ordering, handle leaks, or drop-during-callback hazards:
- **Window / WebView / COM teardown**: `Shell` (`shell.rs:453`, `window/gtk/shell.rs:113`, `window/mac/shell.rs:167` — macOS `Drop` does not explicitly clear `app.setDelegate(None)`/`window.setDelegate(None)`), `WebView` (`webview.rs:592` — event handler tokens never unregistered prior to `controller.Close()`), `TaskPane` (`task_pane.rs:165`), `OfficeScale` (`task_pane.rs:57`), `ThreadTimer` (`webview.rs:709`), `Probe` (`timer_watch.rs:40`), `Timer` (`window/gtk/mod.rs:33`, `window/mac/mod.rs:70`), `Canvas` (`characters.rs:129`), `SaveLabels` (`dialogs.rs:168`), `Handle` (`winhttp.rs:25`), `FolderWatch` (`window/gtk/desktop.rs:33`).
- **Process / Network teardown**: `LoopbackDoor` (`loopback.rs:212` — signals `AtomicBool` + dummy connect, does not join listener thread), `Supervisor` (`surrogate.rs:348`) & `Running` (`surrogate.rs:460` — `TerminateJobObject` + `CloseHandle`).
- **Skin / UI / WASM teardown**: `WindowSession` (`calc-skin-host/src/lib.rs:277`), `Connection` (`:1214`), `Serving` (`:1227`), `Controller` (`dna-onecalc-desktop/src/app.rs:690`), `RenderJob` (`dna-ext-sdk/src/worker.rs:25`), `Board` (`dna-forms/src/runtime.rs:231`), `Painter` (`dna-grid/src/painted/webgl.rs:432` — `WEBGL_lose_context`), `Inner` (`dna-kit/src/pane_web.rs:56`), `Restore` (`dna-terminal/src/terminal.rs:39`).

---

## 5. Production Panics, Unchecked Casts & Wire/Rendering Fragility

Production (non-`#[cfg(test)]`) `.unwrap()` / `.expect()` counts across the 32 crates (**247 total**):
- **Highest clusters**: `calc-skin-host` (**76**: `batch.rs` 14, `lib.rs` 8, `rows.rs` 5, `pivot_rule.rs` 5, `calculation.rs` 5, `office_connection.rs` 4, `contributions.rs` 4, `picture.rs` 3, `dependencies.rs` 3, `cell_format.rs` 3), `dna-skin-runtime` (**39**), `dna-kit` (**24**), `dna-view-app` (**15**), `dna-shell` (**13**), `dna-formula-ui` (**11**: e.g., `clipboard.rs:625,627,636`), `dna-calc-desktop` (**10**), `dna-terminal` (**10**), `platform/calc-platform-desktop` (**7**: `assets.rs:50,55,62`, `surrogate.rs:69`, `window/webview.rs:255`, etc.), `calc-skin` (**6**), `dna-onecalc` (**6**), `dna-grid` (**6**), `dna-view-map` (**4**), `dnacalc` (**4**: incl. `lib.rs:381,394`, `serve.rs:371`).
- **Notable cast / resource amplification spots**:
  - `platform/calc-platform-desktop/src/assets.rs:62-63`: `u64::from_le_bytes(...) as usize` (truncates on 32-bit, though checked against `block.len()` via `checked_add`).
  - `apps/dna-grid/src/painted/webgl.rs:103`: `value as i16` narrowing on vertex/box coordinates; `:373,382,384,406` `len() as i32`; `:413-414` `list.width as u32` (negative `i32` wraps).
  - `apps/dna-calc-desktop/src/app/native_panes.rs:48,82`: JSON `f64 as i32` directly into Win32 `SetWindowPos`.
  - `crates/calc-chart-render/src/raster.rs:42-53`: `raster(chart, width, height)` passes caller dimensions directly to `Pixmap::new(width, height)` with no explicit pixel ceiling (PNG path has no `u16` check, unlike JPG/GIF at `:63,71`).
  - `apps/dna-forms/src/runtime.rs:199`: CalcForms VBA interpreter called with `u64::MAX` step budget (non-terminating loop in a form script freezes the UI thread).

---

## 6. Prioritized Ordered Audit Queue (Pass 2 & Pass 3)

Ordered by **blast radius × exploitability × state complexity**:

| Priority | Slice ID | Target Crates / Files | Primary Audit Focus |
|---|---|---|---|
| **P1 (Critical)** | **S1: Windows WebView2 & Cross-Platform Bridge Security** | `platform/calc-platform-desktop/src/{webview.rs, page_origin.rs, dialogs.rs, window/webview.rs, window/shim.js}`, `apps/dna-calc-desktop/src/app.rs`, `apps/dna-calc-preview/web/desktop-bridge.js` | Missing `WebMessageReceived` origin check & missing `NavigationStarting`/`NewWindowRequested` lockdown on Windows WebView2; `open_url` `ShellExecuteW` scheme validation; `--debug-port` `--remote-allow-origins=*`; wry `evaluate_script("__dnacalcPost")` & download handler fallback; `assets.rs` / `/characters?` CPU+memory amplification. |
| **P2 (Critical)** | **S2: Loopback Servers, MCP Agent Surface & Linux Sandbox** | `apps/dnacalc/src/{serve.rs, serve/agent.rs, office_page.rs, sandbox.rs, lib.rs}`, `platform/calc-platform-desktop/src/loopback.rs`, `apps/dna-calc-desktop/src/agent_door.rs`, `crates/calc-skin-host/src/agent/{protocol.rs, tools.rs}` | `dnacalc serve` unbounded 256 MiB-stack thread-per-connection DoS & unbounded WebSocket frame/message size; Landlock + seccomp BPF syscall coverage (`socketpair`, `userfaultfd`, etc.); MCP JSON-RPC protocol & tool authorization/budget enforcement; capability token handling. |
| **P3 (High)** | **S3: Formula Network/File Routes & Outbound HTTP Transports** | `platform/calc-platform-desktop/src/{winhttp.rs, window/mac/http.rs, window/gtk/http.rs, background.rs, origin.rs}`, `apps/dna-calc-desktop/src/{fetch.rs, file_import.rs, app/files.rs}` | Pre-bounds-check OOM in `winhttp.rs:146` and `mac/http.rs:75`; unbounded thread spawn in `ThreadedFetch`/`Background`; SSRF exposure via `WEBSERVICE`/`IMAGE` (including loopback `LoopbackDoor`); `LocalFiles` TOCTOU, symlink & `/proc/self/environ` read; MOTW edge cases & `write_replacing` symlink race. |
| **P4 (High)** | **S4: Win32/COM/ActiveX/ObjC FFI & Surrogate Lifecycle** | `platform/calc-platform-desktop/src/{shell.rs, task_pane.rs, surrogate.rs, characters.rs, window/mac/shell.rs}`, `crates/calc-form-pane/src/{lib.rs, window.rs, control.rs}`, `apps/dna-calc-desktop/src/app/native_panes.rs`, `apps/dna-onecalc-desktop/src/surrogate.rs` | WndProc panics across FFI (`shell.rs` lacks `catch_unwind`), `atl.dll` null check & ActiveX `CoCreateInstance` gating, `calc-form-pane` COM refcount/`GWLP_USERDATA` `Rc` soundness, `mac/shell.rs` delegate teardown, surrogate Job Object assignment race & unbounded stdout `mpsc` channel, `random_bits()` entropy. |
| **P5 (High)** | **S5: DOM XSS, Sandboxed Office Iframes & Extension Sandbox** | `apps/dna-grid/src/rows.rs` (+ all HTML builders), `apps/dna-formula-ui/src/{clipboard.rs, style.rs}`, `apps/dna-kit/src/{office_panes.rs, command_bar.rs}`, `apps/dna-calc-preview/web/office-frame.html`, `apps/dna-ext-sdk/src/{lib.rs, worker.rs}` | Audit every caller of `dna-grid` `Markup`/`set_inner_html`, clipboard HTML sanitization, `command_bar` SVG `inner_html` & CSS selector injection; verify `<meta>` CSP persistence across `office-frame.html`'s `document.open()/write()`; audit `dna-ext-sdk` ZIP/Ed25519/WASM validator & Worker ABI. |
| **P6 (Medium)** | **S6: STA Re-entrancy, Skin Wire Host & Production Panics** | `apps/dna-calc-desktop/src/{app.rs, carrier.rs}`, `crates/calc-skin-host/src/{lib.rs, batch.rs, wire_session.rs, waiting_macro.rs, file_grants.rs}`, `crates/calc-skin/src/wire.rs`, `apps/dna-kit/src/session.rs`, `apps/dna-skin-runtime/src/` | `RefCell` re-entrancy panics (`app.rs:797` `self.skin.borrow()` during nested pumps), `HOLDING`/`ASKING` unwind safety, `break_held` & `extras` unbounded growth, 76 prod `unwrap`/`expect` in `calc-skin-host` & 39 in `dna-skin-runtime`, `HoldSecret` & `GrantedFiles` lifecycle. |
| **P7 (Medium)** | **S7: TUI Escape Injection, Forms Runtime & PDF/SVG/WebGL Rendering** | `apps/dna-terminal/src/{terminal.rs, window.rs}`, `apps/dna-forms/src/runtime.rs`, `crates/calc-grid-draw/src/{pdf.rs, picture.rs, fonts.rs}`, `crates/calc-page-export/src/lib.rs`, `crates/calc-chart-render/src/{svg.rs, raster.rs}`, `crates/calc-form-drawing/src/svg.rs`, `apps/dna-grid/src/painted/webgl.rs` | `dna-terminal` `SetTitle` OSC/control-char injection; `dna-forms` `u64::MAX` CalcVBA interpreter budget; WebGL `i16`/`u32` coordinate narrowing & resource bounds; PDF/chart raster memory ceilings & SVG escaping completeness. |
