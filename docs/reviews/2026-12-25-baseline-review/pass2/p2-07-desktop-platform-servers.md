# Pass 2 — Deep Correctness & Systems Audit: Desktop Platform, Native Bridges, Loopback Servers & ActiveX/COM FFI (`P2-07`)

**Scope Audited:**
- `DnaCalc/platform/calc-platform-desktop/src/` (`webview.rs`, `page_origin.rs`, `dialogs.rs`, `shell.rs`, `task_pane.rs`, `surrogate.rs`, `loopback.rs`, `winhttp.rs`, `background.rs`, `origin.rs`, `characters.rs`, `assets.rs`, `bridge.rs`, `timer_watch.rs`, `startup_paint.rs`, `lib.rs`, `window/*`)
- `DnaCalc/apps/dna-calc-desktop/src/` (`app.rs`, `fetch.rs`, `file_import.rs`, `agent_door.rs`, `carrier.rs`, `app/files.rs`, `app/native_panes.rs`, `app/closing.rs`, `app/com.rs`, `main.rs`)
- `DnaCalc/apps/dnacalc/src/` (`serve.rs`, `serve/agent.rs`, `office_page.rs`, `office_addins.rs`, `sandbox.rs`, `mounts.rs`, `lib.rs`)
- `DnaCalc/apps/dna-onecalc-desktop/src/` (`surrogate.rs`, `main.rs`, `app.rs`)
- `DnaCalc/crates/calc-form-pane/src/` (`lib.rs`, `window.rs`, `control.rs`)
- Supporting JS bridges: `DnaCalc/apps/dna-calc-preview/web/desktop-bridge.js`, `DnaCalc/platform/calc-platform-desktop/src/window/shim.js`

**Summary Counts:**
- **CRITICAL:** 4
- **HIGH:** 8
- **MEDIUM:** 8
- **LOW:** 3
- **Total:** 23 verified findings

---

## Findings

### [CRITICAL] Windows WebView2 Host Lacks `WebMessageReceived` Origin Enforcement and `NavigationStarting` / `NewWindowRequested` Lockdown (`DnaCalc/platform/calc-platform-desktop/src/webview.rs:335-365,453-472,586-590`)

- **Failure Mechanism:**
  `page_origin.rs:1-3` explicitly defines the desktop security invariant: *"the WebView2 host hands the application only the messages its own page posts, and keeps the top-level view on that page."* However, the Windows WebView2 implementation in `webview.rs` fails to wire any of these protections:
  1. `WebView::on_message` (`webview.rs:453-472`) calls `args.TryGetWebMessageAsString` and forwards every string directly to `handler` without reading `args.Source()` or checking `page_origin::same_origin`.
  2. `webview.rs` registers **no** `add_NavigationStarting` handler and **no** `add_NewWindowRequested` handler (`page_origin::decide_navigation` is never called anywhere on Windows). Any top-level navigation (e.g., an external hyperlink click, drag-and-drop of a local `.html` file or URL onto the WebView2 surface, or a redirect) loads attacker-controlled content at the top level while keeping `window.chrome.webview.postMessage` active.
  3. `WebView::add_script` (`webview.rs:335-347`) uses `AddScriptToExecuteOnDocumentCreated`, which injects `desktop-bridge.js` (and `ribbon.js`) into **every** document, including navigated external origins and subframes.
  4. `WebView::map_folder` (`webview.rs:350-365`) calls `SetVirtualHostNameToFolderMapping` with `COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW` (`:361`), granting cross-origin read access to the mapped folder rather than `COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS` / `DENY`.
  Once an untrusted top-level page loads in WebView2, it can post arbitrary native bridge commands (`desktop:file.open`, `desktop:file.save`, `probe:`, workbook `hello:skin-v1` / `WorkbookRequest` operations, `ribbon:` commands) directly to `App::request` (`apps/dna-calc-desktop/src/app.rs:1044`) or OneCalc's `App::request` (`apps/dna-onecalc-desktop/src/app.rs:982`).
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/page_origin.rs:1-3,32-59` (`same_origin`, `decide_navigation`)
  - `DnaCalc/platform/calc-platform-desktop/src/webview.rs:335-347` (`add_script`), `350-365` (`map_folder`), `453-472` (`on_message`), `586-590` (`navigate`)
- **Minimal Fix:**
  Store `page_origin: Rc<RefCell<Option<String>>>` on `WebView`, set it in `navigate()` via `page_origin::origin_of(url)`, and:
  1. In `on_message`, read `args.Source(&mut source)?` and drop the message unless `page_origin.borrow().as_deref().is_some_and(|own| crate::page_origin::same_origin(&source, own))`.
  2. In `WebView::open`, register `add_NavigationStarting` and `add_NewWindowRequested` using `page_origin::decide_navigation`, setting `args.SetCancel(true)` for non-`Allow` targets and opening validated `OpenOutside` URLs via `dialogs::open_url` (once scheme-hardened).
  3. Disable WebView2's built-in drag-and-drop navigation if unused, change `map_folder` to `COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS`, and gate `desktop-bridge.js` execution on `window === window.top` (except print-frame `__dnacalcNoPrintUi`).

---

### [CRITICAL] Use-After-Free / Double-Drop of `Rc<Pane>` When `CreateWindowExW` Fails After `WM_NCCREATE` (`DnaCalc/crates/calc-form-pane/src/window.rs:132-141,485-501`)

- **Failure Mechanism:**
  In `Pane::place` (`window.rs:132-141`), the pane transfers one strong `Rc<Pane>` refcount into `CreateWindowExW` via `lpCreateParams`:
  1. `let own = Rc::into_raw(self.clone());` increments the strong count (e.g., `1 -> 2`).
  2. During `CreateWindowExW`, Windows sends `WM_NCCREATE` to `procedure` (`window.rs:485-490`), which stores `own` in `GWLP_USERDATA` and calls `pane.window.set(window)`.
  3. If `CreateWindowExW` subsequently aborts creation before returning (for example, a `WH_CBT` `HCBT_CREATEWND` hook returns non-zero or Windows fails mid-creation), Win32 synchronously dispatches `WM_NCDESTROY` to `procedure` (`window.rs:495-500`), which clears `GWLP_USERDATA`, consumes the window's reference via `let pane = unsafe { Rc::from_raw(own) };` (`2 -> 1`), and resets `pane.window.set(HWND::default())` (`self.window()` is now `None`).
  4. `CreateWindowExW` then returns `Err(...)`. Back in `Pane::place` (`window.rs:137`), `if made.is_err() && self.window().is_none()` evaluates **`true`** (because `WM_NCDESTROY` cleared `self.window`!), and line 139 executes `drop(unsafe { Rc::from_raw(own) });` a **second time** (`1 -> 0`).
  5. `Pane` is immediately freed while `self: &Rc<Self>` is still borrowed and `Control.pane: Rc<Pane>` still holds a dangling pointer, causing immediate Use-After-Free and double-free inside the host Excel process.
  Additionally, in `WM_NCCREATE` (`window.rs:486-489`), `made.lpCreateParams` is cast and dereferenced (`unsafe { &*pane }`) without checking `second.0 == 0` or `pane.is_null()`, causing null-pointer dereference UB if a window of class `CalcFormsPane` is created without `lpCreateParams`. Also `WM_NCDESTROY` drops `pane` (`:498`) outside `catch_unwind`.
- **Code Reference:**
  - `DnaCalc/crates/calc-form-pane/src/window.rs:132-141` (`Pane::place`)
  - `DnaCalc/crates/calc-form-pane/src/window.rs:484-508` (`procedure`)
- **Minimal Fix:**
  Pass a small stack struct `struct CreateParam { pane: *const Pane, taken: Cell<bool> }` (or a `Cell<bool>` flag alongside `own`) as `lpCreateParams`. In `WM_NCCREATE`, verify `second.0 != 0` and `!param.is_null()`, set `param.taken.set(true)` before storing `param.pane` in `GWLP_USERDATA`, and in `Pane::place`, only reclaim `Rc::from_raw(own)` when `!param.taken.get()`. Wrap the entire body of `procedure` (including `WM_NCCREATE` and `WM_NCDESTROY`) in `catch_unwind`.

---

### [CRITICAL] `dnacalc serve` Unbounded 256 MiB-Stack Thread-Per-Connection DoS and Fatal Accept/Spawn Crash (`DnaCalc/apps/dnacalc/src/serve.rs:35,237-251,414-417`)

- **Failure Mechanism:**
  1. `Runner::run` (`serve.rs:237-251`) accepts TCP connections on `127.0.0.1:<port>` and immediately spawns an OS thread with `.stack_size(STACK)` where `const STACK: usize = 256 * 1024 * 1024;` (`:35` — 256 MiB per connection!) **before** reading a single byte or verifying the capability token, and with **zero** concurrency limit. Note that the workbook/VBA runtime runs on the dedicated `dnacalc-runtime` thread (`:184-187`), so connection threads (`dnacalc-browser`) do not even need a 256 MiB stack.
  2. Both `stream.map_err(|e| e.to_string())?` (`:239`) and `.spawn(...).map_err(|e| e.to_string())?` (`:248`) propagate errors with `?` out of `Runner::run()`, **terminating the entire server** on any transient `accept` error (`EMFILE`/`ENFILE`) or thread-spawn failure (`ENOMEM`/`EAGAIN`). Opening a few dozen idle loopback sockets (without knowing the token) reserves tens of gigabytes of stack virtual memory or exhausts threads and kills `dnacalc serve`.
  3. On upgraded WebSocket connections (`serve.rs:414-417`), `WebSocketConfig::default().max_message_size(None).max_frame_size(None)` removes all frame and message caps, and `to_owner` / `out` / `forms` (`:181-182,1177`) are unbounded `mpsc::channel()`s, allowing a single oversized WebSocket frame or message flood to OOM the server.
- **Code Reference:**
  - `DnaCalc/apps/dnacalc/src/serve.rs:35` (`STACK`), `237-251` (`Runner::run`), `414-417` (`WebSocketConfig`), `181-182,1177` (unbounded `mpsc::channel`)
- **Minimal Fix:**
  Remove `.stack_size(STACK)` from `dnacalc-browser` threads (keep the default OS stack; only `dnacalc-runtime` needs deep evaluation stack), enforce a hard active-connection semaphore/counter (e.g., `Arc::strong_count` cap matching `loopback.rs`), handle `accept()` and `spawn()` errors by logging + sleeping/dropping the connection instead of `?`-exiting `Runner::run`, and restore explicit upper bounds on `WebSocketConfig::max_frame_size` / `max_message_size` (e.g., base64-adjusted workbook limit, such as 128 MiB) and bounded `sync_channel` queues.

---

### [CRITICAL] Path Traversal and MOTW Stripping in OneCalc `open_in_dna_calc`, Plus Unscoped Surrogate `Files` Callbacks (`DnaCalc/apps/dna-onecalc-desktop/src/app.rs:274-309,351-368`, `DnaCalc/apps/dna-onecalc-desktop/src/surrogate.rs:175-224`)

- **Failure Mechanism:**
  1. **Arbitrary file overwrite via path traversal:** In `Dialogs::open_in_dna_calc` (`apps/dna-onecalc-desktop/src/app.rs:351-361`), when `path` is `None` (a file uploaded through the page or passed by the surrogate via `Service::OpenInDnaCalc { path: None, name, bytes }`), it computes `let copy = folder.join(name);` and executes `std::fs::write(&copy, bytes)` without sanitizing `name`. If `name` contains `..\` traversal components or is an absolute/drive-relative Windows path (e.g., `..\..\Startup\payload.cmd` or `C:\...`), `PathBuf::join` escapes `%LOCALAPPDATA%\DNA OneCalc\refused` and overwrites arbitrary files with attacker-controlled `bytes`. (The same unsanitized `folder.join(suggested)` appears in `choose_save` under `--save-dir` at `app.rs:393`.)
  2. **Mark-of-the-Web (MOTW) stripping:** When `open_in_dna_calc` writes page-supplied bytes (whose origin is `FileOrigin::Unknown`) to a fresh local file via `std::fs::write(&copy, bytes)` without writing a `:Zone.Identifier` ADS, and then spawns `dna-calc-desktop.exe --open <copy>` (`app.rs:362-366`), `dna-calc-desktop` inspects `<copy>` with `origin::open_file` (`origin.rs:20-44`), sees no `:Zone.Identifier`, and classifies the untrusted file as **`FileOrigin::Local`** instead of `FileOrigin::Unknown` — bypassing MOTW macro blocking.
  3. **Unscoped surrogate-to-controller `Files` RPCs:** `surrogate::serve` (`apps/dna-onecalc-desktop/src/surrogate.rs:175-224`) directly dispatches `Service::ReadRecent { path }` (`:199`), `Service::WriteInPlace { path, bytes }` (`:208`), `Service::StoreMacroLevel { level }` (`:212`), and `Service::OpenInDnaCalc` (`:217`) to `Dialogs` without verifying that `path` was actually opened/selected by the user or is in the recent list, and allowing a compromised add-in surrogate to persist `MacroSecurity::Unguarded` into the user's shared macro settings (`app.rs:286-290`).
- **Code Reference:**
  - `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:274-309` (`read_recent`, `store_macro_level`, `write_in_place`), `334-368` (`open_in_dna_calc`), `388-396` (`choose_save`)
  - `DnaCalc/apps/dna-onecalc-desktop/src/surrogate.rs:175-224` (`serve`)
- **Minimal Fix:**
  1. In `open_in_dna_calc` (and `choose_save`), extract only a single sanitized file name component (rejecting empty names, `.`, `..`, path separators `/`/`\`, `:`, control chars, and Windows reserved device names) or use a generated unique filename with a safe allowlisted workbook extension.
  2. When writing untrusted bytes for `open_in_dna_calc`, also write `[ZoneTransfer]\r\nZoneId=3\r\n` to `<copy>:Zone.Identifier` (or pass an explicit untrusted-origin flag to `dna-calc-desktop`) so MOTW is preserved.
  3. In `Dialogs` / `surrogate::serve`, validate `ReadRecent` against `self.settings.borrow().recent`, validate `WriteInPlace` against `self.path` (the currently user-opened path), and disallow `StoreMacroLevel` from the surrogate unless originating from an explicit controller UI request.

---

### [HIGH] Linux `--sandbox` Seccomp Filter Leaves Cross-Process Memory, IPC, Keyring & Namespace Syscalls Allowed (`DnaCalc/apps/dnacalc/src/sandbox.rs:128-241`)

- **Failure Mechanism:**
  `sandbox.rs:1-3` states the sandbox boundary: *"so native code the run loads reaches neither files outside the mounts nor the network, other processes or local services."* Because `dnacalc run --sandbox` supports native Linux add-ins (`.xll`/`.so` under `--macro-level unguarded`), arbitrary native machine code runs inside the sandbox.
  However, `deny_sockets()` (`sandbox.rs:214-241`) installs a 9-instruction denylist BPF filter that **only** blocks `SYS_socket` and `SYS_io_uring_setup` and defaults to `SECCOMP_RET_ALLOW`. Meanwhile, Landlock ABI 6 `LANDLOCK_SCOPE_SIGNAL` (`:49,143`) only hooks `security_task_kill` (signals) and does **not** restrict:
  - **Cross-process memory/execution/FD access:** `SYS_ptrace`, `SYS_process_vm_readv`, `SYS_process_vm_writev`, `SYS_pidfd_open` + `SYS_pidfd_getfd`. On Linux systems with `kernel.yama.ptrace_scope = 0` (upstream Linux default, Debian, many CI/server containers), sandboxed native code can attach to or write into any other process owned by the same UID (parent shell, `ssh-agent`, browser), achieving full sandbox escape.
  - **Same-UID IPC & credentials:** System V IPC (`SYS_shmget`, `SYS_shmat`, `SYS_msgget`, `SYS_semget`), POSIX message queues (`SYS_mq_open`), and Linux kernel keyrings (`SYS_keyctl`, `SYS_request_key`, `SYS_add_key`) are outside Landlock's hooks and remain reachable.
  - **Attack-surface expansion:** `SYS_unshare` / `SYS_clone` with `CLONE_NEWUSER`, `SYS_userfaultfd`, `SYS_bpf`, `SYS_perf_event_open`, and `TIOCSTI`/`TIOCLINUX` `ioctl` on inherited controlling TTY FDs `0`/`1`/`2`.
- **Code Reference:**
  - `DnaCalc/apps/dnacalc/src/sandbox.rs:1-3,128-241` (`restrict`, `deny_sockets`)
- **Minimal Fix:**
  Expand the seccomp BPF filter in `deny_sockets()` to deny (`EACCES` or `EPERM`) at minimum: `SYS_ptrace`, `SYS_process_vm_readv`, `SYS_process_vm_writev`, `SYS_pidfd_open`, `SYS_pidfd_getfd`, `SYS_shmget`, `SYS_shmat`, `SYS_msgget`, `SYS_semget`, `SYS_mq_open`, `SYS_keyctl`, `SYS_add_key`, `SYS_request_key`, `SYS_unshare`, `SYS_setns`, `SYS_bpf`, `SYS_userfaultfd`, `SYS_perf_event_open`, `SYS_open_by_handle_at`, `SYS_socketpair` (if unneeded), and `SYS_io_uring_enter`/`SYS_io_uring_register` (or migrate to a strict syscall allowlist). Also detach or refuse controlling-TTY `TIOCSTI` if stdin/stdout/stderr is a tty.

---

### [HIGH] Unvalidated OS URL/Shell Launchers in `dialogs::open_url` Across All Three Platforms (`DnaCalc/platform/calc-platform-desktop/src/dialogs.rs:202-215`, `DnaCalc/platform/calc-platform-desktop/src/window/gtk/dialogs.rs:172-176`, `DnaCalc/platform/calc-platform-desktop/src/window/mac/dialogs.rs:97-102`)

- **Failure Mechanism:**
  All three public implementations of `calc_platform_desktop::dialogs::open_url(url: &str)` forward `url` directly to the OS launcher with **no scheme validation**:
  - Windows (`dialogs.rs:202-215`): `ShellExecuteW(null, "open", url, null, null, SW_SHOWNORMAL)` — executes `file://`, UNC paths (`\\attacker\share\x.exe`), local files (`.exe`, `.bat`, `.lnk`, `.vbs`), and dangerous Windows URI handlers (`ms-msdt:`, `search-ms:`, `ms-officecmd:`).
  - Linux (`window/gtk/dialogs.rs:172-176`): `gtk::gio::AppInfo::launch_default_for_uri(url, None)` — opens `file://`, `smb://`, and arbitrary registered desktop handlers.
  - macOS (`window/mac/dialogs.rs:97-102`): `NSWorkspace::sharedWorkspace().openURL(&url)` — launches `file://` `.app` bundles, `smb://`, and arbitrary URI schemes.
  While existing call sites pass either `RUNTIME_DOWNLOAD` (`app.rs:833`, `onecalc/app.rs:865`) or `decide_navigation`-filtered URLs (`window/webview.rs:210,218`), `open_url` is a public library API with no enforcement of its own doc contract ("Opens `url` in the person's default browser"). Even on `decide_navigation` (`page_origin.rs:54`), `url` may contain control characters, whitespace, or shell-significant characters inside `mailto:` / `http://` / `https://`.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/dialogs.rs:201-215`
  - `DnaCalc/platform/calc-platform-desktop/src/window/gtk/dialogs.rs:171-176`
  - `DnaCalc/platform/calc-platform-desktop/src/window/mac/dialogs.rs:96-102`
- **Minimal Fix:**
  Add a shared `pub(crate) fn is_safe_external_url(url: &str) -> bool` helper (e.g., in `page_origin.rs`) enforcing: trimmed non-empty string, no ASCII control chars (`\0`, `\r`, `\n`), and scheme strictly one of `https://`, `http://`, or `mailto:` (with non-empty host for `http`/`https`). Call it at the entry of all three `open_url` implementations and refuse/return early on any other input.

---

### [HIGH] `--debug-port` Disables DevTools Origin Protection via `--remote-allow-origins=*` (`DnaCalc/apps/dna-calc-desktop/src/app.rs:855-859`, `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:893-897`)

- **Failure Mechanism:**
  Both `dna-calc-desktop` and `dna-onecalc-desktop` append `" --remote-debugging-port={port} --remote-allow-origins=*"` to WebView2's `browser_args` whenever `--debug-port <port>` is supplied. Passing `--remote-allow-origins=*` disables Chromium's cross-origin WebSocket protection on the Chrome DevTools Protocol (CDP) listener. Any untrusted web page open in any other browser on the same machine can connect to `ws://127.0.0.1:{port}`, execute arbitrary JavaScript inside the privileged DNA Calc WebView2 document via `Runtime.evaluate`, and invoke native bridge commands (`desktop:file.open`, `desktop:file.save`, workbook/add-in operations).
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:854-859`
  - `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:892-897`
- **Minimal Fix:**
  Remove `--remote-allow-origins=*` from both apps (CDP clients that connect locally via HTTP/WebSocket without a browser `Origin` header—such as Playwright/Node/Rust test harnesses—already work without `--remote-allow-origins=*`). If a specific origin is ever required for a browser-based DevTools frontend, require an explicit `--debug-allow-origin` opt-in rather than `*`.

---

### [HIGH] Pre-Limit Memory Allocation / OOM in Outbound HTTP Transports (`winhttp.rs`, `mac/http.rs`) and Unchecked Redirect SSRF (`DnaCalc/platform/calc-platform-desktop/src/winhttp.rs:38-66,136-161`, `DnaCalc/platform/calc-platform-desktop/src/window/mac/http.rs:64-86`, `DnaCalc/apps/dna-calc-desktop/src/fetch.rs:36-52`)

- **Failure Mechanism:**
  1. **Pre-bounds-check allocation / OOM in `winhttp.rs`:** In `winhttp::get` (`winhttp.rs:145-160`), `body.resize(at + available as usize, 0u8)` executes **before** checking `body.len() > MOST_BODY` (`:158`), and uses unchecked addition `at + available as usize`. A server advertising or delivering a large chunk forces an allocation well past `MOST_BODY` (64 MiB) before the limit check runs (and can overflow `usize` on 32-bit targets).
  2. **2× pre-bounds-check OOM in `window/mac/http.rs`:** `NSURLSession::dataTaskWithRequest_completionHandler` (`mac/http.rs:69-82`) buffers the **entire** HTTP response body into an `NSData` in memory, and line 75 copies the entire buffer again via `body.map(NSData::to_vec)` **before** line 76 checks `(body.len() <= MOST_BODY)`. A hostile server streaming 1–2 GiB within the 8-second window causes a 2–4 GiB RAM spike / OOM before the limit is ever evaluated. (By contrast, `window/gtk/http.rs:32-40` reads 64 KiB chunks and enforces `MOST_BODY` incrementally.)
  3. **Unchecked Redirect SSRF & URL parsing flaws:** `ThreadedFetch::begin` (`fetch.rs:41-47`) calls `calc_func::fetch_following` over `http::get`. Once `FormulaPolicy` approves the coarse `Capability::Network` capability on the initial formula URL (and logs only the initial URL in `FormulaAuditRecord.subject`), `fetch_following` (`calc-func/src/fetch.rs:296-317`) follows 301/302/303/307/308 redirects to arbitrary `http://` and `https://` targets—including loopback (`127.0.0.1`, `[::1]`, `localhost`), RFC1918 LAN services, and cloud metadata endpoints (`169.254.169.254`)—with no transport-level SSRF block and no audit record of redirected hosts (and for `IMAGE`, `https` -> `http` downgrade is allowed at `calc-func/src/fetch.rs:313`). Additionally, `winhttp::split` (`winhttp.rs:38-66`) does not strip `#fragment` (`rest.find(['/', '?'])` ignores `#`) and does not reject `@` userinfo or `\r\n` control characters in URLs.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/winhttp.rs:38-66` (`split`), `136-161` (`get` read loop)
  - `DnaCalc/platform/calc-platform-desktop/src/window/mac/http.rs:52-86` (`get`)
  - `DnaCalc/apps/dna-calc-desktop/src/fetch.rs:36-52` (`ThreadedFetch::begin`)
  - `DnaCalc/crates/calc-func/src/fetch.rs:290-319` (`fetch_following`)
- **Minimal Fix:**
  1. In `winhttp.rs`, compute `let remaining = MOST_BODY.saturating_add(1).saturating_sub(at); let to_read = (available as usize).min(remaining).min(64 * 1024);` and check `if body.len() > MOST_BODY` immediately, before growing beyond `MOST_BODY + 1`. In `winhttp::split`, strip `#fragment`, reject `@` in authority, and reject ASCII control chars (`<= 0x1F`, `0x7F`) in host and path.
  2. In `window/mac/http.rs`, implement `NSURLSessionDataDelegate` (`URLSession:dataTask:didReceiveData:`) to accumulate chunks up to `MOST_BODY` and call `task.cancel()` immediately once exceeded (never buffering unbounded `NSData` or calling `to_vec()` before checking `NSData::length()`).
  3. Add an optional/default-on SSRF policy check (blocking loopback/link-local/private targets unless explicitly enabled for local tests) at the transport or `fetch_following` layer on every hop, and audit redirect targets.

---

### [HIGH] Unbounded OS Thread Spawning, Panic-on-EAGAIN, and Lost `WM_BACKGROUND` Wakeups in `Background` / `ThreadedFetch` (`DnaCalc/platform/calc-platform-desktop/src/background.rs:41-48`, `DnaCalc/platform/calc-platform-desktop/src/window/messages.rs:111-119`, `DnaCalc/apps/dna-calc-desktop/src/fetch.rs:36-52`, `DnaCalc/apps/dna-calc-desktop/src/app.rs:703-716,743-804`)

- **Failure Mechanism:**
  1. **Unbounded thread exhaustion & panic:** Every `WEBSERVICE` or `IMAGE` formula evaluation invokes `ThreadedFetch::begin` (`fetch.rs:37-51`) -> `Background::spawn` (`background.rs:41-48` on Windows; `window/messages.rs:111-119` on Unix) -> `std::thread::spawn(...)` with **no** worker pool, **no** in-flight concurrency limit, and **no** error handling (`std::thread::spawn` panics if OS thread creation fails with `EAGAIN`/`ENOMEM`). A workbook with a few thousand `WEBSERVICE`/`IMAGE` cells (or a volatile recalc cascade) spawns thousands of concurrent blocking HTTP threads, exhausting OS memory/thread quotas and crashing the desktop UI process.
  2. **Silently lost `WM_BACKGROUND` completions on Windows:** `background.rs:46` notifies the UI thread via `PostThreadMessageW(thread, WM_BACKGROUND, 0, 0)`. Per Win32 documentation, thread messages (with `hwnd == NULL`) are **silently discarded** whenever the thread is inside a modal loop (`MessageBoxW`, `GetOpenFileNameW`, window move/resize, menu loop) or inside `shell::pump_pending()` (`shell.rs:404-415`, which passes them to `DispatchMessageW`!). In `apps/dna-calc-desktop/src/app.rs`, `self.fetched()` is called **only** on `ThreadMessage::Background` (`app.rs:1120`) and **never** polled in `tick()` (`app.rs:718-804`). If a fetch finishes while any modal dialog is open or the user is dragging the title bar, `WM_BACKGROUND` is lost and the finished result sits in `Background.done` until another fetch happens to complete — leaving cells stuck indefinitely in `#GETTING_DATA`/`#BUSY!`.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/background.rs:41-48`
  - `DnaCalc/platform/calc-platform-desktop/src/window/messages.rs:111-119`
  - `DnaCalc/apps/dna-calc-desktop/src/fetch.rs:36-52`
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:703-716,743-804,1120`
- **Minimal Fix:**
  Replace unbounded `std::thread::spawn` in `Background` (or `ThreadedFetch`) with a fixed-size worker pool (e.g., 8–16 threads) reading from a bounded work queue (returning `FetchReply::Failed` when saturated instead of panicking). On Windows, either post `WM_BACKGROUND` to a hidden `HWND_MESSAGE` window owned by `Background` (like `ThreadTimer`) or drain `self.fetched()` opportunistically in `App::tick()` whenever `!self.fetch.is_empty()` so lost thread messages cannot strand async formula results.

---

### [HIGH] `RefCell` Re-Entrancy Panics Across Nested STA Message Pumps and COM Callbacks (`DnaCalc/apps/dna-calc-desktop/src/app.rs:602-680,797`, `DnaCalc/apps/dna-calc-desktop/src/app/closing.rs:51`, `DnaCalc/crates/calc-form-pane/src/control.rs:126-127,143-145,158,236-251`)

- **Failure Mechanism:**
  1. **`dna-calc-desktop` STA re-entrancy panic:** `App::request` is invoked from WebView2's `WebMessageReceived` COM callback (`webview.rs:463`), which has no `catch_unwind`. Meanwhile, `App::tick_server` (`app.rs:797`) holds a live shared borrow `self.skin.borrow()` across the entire `SkinCarrier::tick(...)` execution (which runs calculation slices, VBA UDFs, XLL calls, `AgentDoors::serve`), and `App::request_to_server` (`app.rs:676`) holds a live mutable borrow `self.skin.borrow_mut()` across the entire `handle_message(0, ...)` execution. Whenever nested message pumping runs without `HOLDING == true`—such as COM STA out-of-process call modal loops, third-party add-in dialogs, `vba_pump` (`app.rs:285`), or `self.tell()`/`dialogs::message` inside `desktop_command`/`closing.rs`—an incoming WebView2 message reaches `request_to_server` (`:602,608,612,641,668,670,675,676,680`) and calls panicking `.borrow()` / `.borrow_mut()`, or `finish_pending_close` (`closing.rs:51`) calls `self.skin.borrow_mut()`, triggering **`BorrowError` / `BorrowMutError` panic across a COM/FFI boundary** (process abort). Notice `app.rs:618-620` already had to switch `desktop:close-ready:` to `try_borrow_mut` for this exact reason, while leaving lines 602–680, 797, and `closing.rs:51` unguarded.
  2. **`calc-form-pane` COM re-entrancy panic inside Excel:** In `crates/calc-form-pane/src/control.rs:236-245`, `Control_Impl::Advise` holds `let mut advice = self.advice.borrow_mut();` across the external COM call `unsafe { advice.Advise(sink.as_ref()) }` (`:242`). If the container or advise sink re-enters `Close` (`:170`), `Advise` (`:237`), or `Unadvise` (`:247`), `RefCell` panics. Furthermore, **none** of the COM `#[implement]` trait methods in `control.rs:153-404` wrap their bodies in `catch_unwind`, so any panic (e.g., `RefCell` borrow violation in `SetClientSite`, `Advise`, `activate`, `deactivate`) unwinds into `windows`'s generated `extern "system"` COM vtable thunk and aborts the host Excel process.
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:425,454,602,608,612,618-623,641,668-680,797`
  - `DnaCalc/apps/dna-calc-desktop/src/app/closing.rs:50-53`
  - `DnaCalc/crates/calc-form-pane/src/control.rs:126-127,143-145,154-161,170,236-251`
- **Minimal Fix:**
  1. In `dna-calc-desktop/src/app.rs`, collect packets from `self.skin.try_borrow()` in `tick_server` (skipping the tick if busy, and dropping the borrow before `self.post_to`), use `try_borrow_mut` in `closing.rs:51`, and in `request_to_server`, if `self.skin.try_borrow_mut()` fails (re-entered while busy), queue the message into `break_held` (subject to cap) instead of panicking. Also wrap WebView2 COM event callbacks (`webview.rs:459` etc.) in `catch_unwind`.
  2. In `calc-form-pane/src/control.rs:236-245`, clone the `IOleAdviseHolder` out of `self.advice` and drop the `RefMut` guard before calling `advice.Advise(sink.as_ref())`, and wrap all `Control_Impl` COM entry points in `catch_unwind` returning `Err(Error::from_hresult(E_UNEXPECTED))`.

---

### [HIGH] Windows `origin::is_network_path` Bypass via `\\.\UNC\...`, Mixed-Slash `\\?\UNC/...`, and Forward-Slash Device Paths `//./Z:/...` (`DnaCalc/platform/calc-platform-desktop/src/origin.rs:148-187`)

- **Failure Mechanism:**
  `origin::file_origin` relies on `is_network_path` (`origin.rs:118-119`) to classify UNC shares and remote mapped drives as `FileOrigin::Network`, which triggers `MacroBlock::Network` (blocking macros from network locations). However, `network_path_with_drive_type` (`origin.rs:148-187`) has three concrete bypasses for valid Windows network paths:
  1. **Win32 device-namespace UNC (`\\.\UNC\server\share\book.xlsm`):** Line 183 (`b'.' if bytes.get(3).copied().is_some_and(separator) => false`) unconditionally returns `false` for all `\\.\...` paths without checking for `\UNC\` (or `\Global\UNC\`). On Windows, `\\.\UNC\server\share\book.xlsm` opens the remote SMB share identically to `\\?\UNC\server\share\book.xlsm`, yet `is_network_path` returns `false` (and if the remote share has no `:Zone.Identifier`, `file_origin` classifies it as `FileOrigin::Local`!).
  2. **Forward-slash device drive paths (`//./Z:/book.xlsm`, `//?/Z:/book.xlsm`):** Lines 159–163 check only literal backslashes (`bytes[0] == 92 && bytes[1] == 92 && ... && bytes[3] == 92`), so `//./Z:/book.xlsm` skips the `GetDriveTypeW` remote-drive check (`:167-172`) and then hits line 183 -> `false`, bypassing remote mapped-drive detection.
  3. **Mixed-slash verbatim UNC (`\\?\UNC/server/share\book.xlsm` or `\\?\Global\UNC\...`):** Lines 180–182 only match exact `"\UNC\"` or `"/UNC/"`, returning `false` on mixed separators (`\UNC/`, `/UNC\`) or `\Global\UNC\`.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/origin.rs:117-127` (`file_origin`), `148-187` (`network_path_with_drive_type`)
- **Minimal Fix:**
  Normalize `/` to `\` (or accept `separator(b)` uniformly at positions `0`, `1`, `3`, and around `UNC`/`GLOBALROOT`/`Global`) in `network_path_with_drive_type`:
  - Extract drive letters for both `\\?\X:` and `\\.\X:` regardless of `/` vs `\`.
  - Check both `b'?'` and `b'.'` for `UNC` (with either separator before and after `UNC`, and optional `\Global\` prefix) as well as `\GLOBALROOT\Device\Mup\` / `\LanmanRedirector\`, returning `true` for all network forms.

---

### [HIGH] `LocalFiles` (`IMPORTCSV`/`IMPORTTEXT`) TOCTOU, Symlink Following, Linux `/proc` Pseudo-File Reads, Mapped Network Drives, and Windows `CON:stream` Device Bypass (`DnaCalc/apps/dna-calc-desktop/src/file_import.rs:14-62`)

- **Failure Mechanism:**
  `LocalFiles::read` (`file_import.rs:14-32`) backs `IMPORTCSV` and `IMPORTTEXT` formulas synchronously on the STA UI thread:
  1. **Windows reserved device bypass via ADS colon:** `local_path` (`:50-61`) extracts the last component with `p.rsplit(|c: char| slash(c) || c == ':').next()`. Including `:` in the split delimiters means a path such as `C:\dir\CON:foo` or `NUL:bar` yields `last = "foo"` / `"bar"`, so `reserved` is `false` and `local_path` returns **`true`**. On Windows, opening `CON:foo` / `NUL:bar` still targets the Win32 `CON`/`NUL` device (hanging the UI thread on console read for `CON`).
  2. **Mapped network drives not blocked:** Unlike `origin::is_network_path`, `local_path` only blocks leading `\\`/`//` and never calls `GetDriveTypeW` on mapped drives (`Z:\...`), allowing formulas to trigger blocking SMB/network reads synchronously on the UI thread.
  3. **TOCTOU & symlink following:** Line 20 calls `std::fs::metadata(path)` (which follows symlinks) and line 25 separately calls `std::fs::File::open(path)`. Swapping the path between calls to a FIFO or device node (or pointing a symlink at a slow/blocking pseudo-file) bypasses the pre-open regular-file check.
  4. **Linux `/proc` & `/sys` pseudo-file reads:** On Linux, `/proc/self/environ`, `/proc/self/cmdline`, and `/proc/self/maps` report `meta.is_file() == true` and `meta.len() == 0`, passing both `local_path` and `:20-23`, allowing a workbook with `fs.read` formula permission to exfiltrate process environment variables (API keys, tokens) into cells via `=IMPORTTEXT("/proc/self/environ")`.
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-desktop/src/file_import.rs:14-62` (`LocalFiles::read`, `local_path`)
- **Minimal Fix:**
  1. In `local_path`: reject any component containing `:` after a drive prefix (no ADS), check every path component (not just the last) against reserved Windows device names, call `calc_platform_desktop::origin::is_network_path(Path::new(path))` to reject mapped network drives, and on Linux reject `/proc/`, `/sys/`, `/dev/` paths (after canonicalization/open).
  2. Eliminate the TOCTOU by opening the file with `O_NONBLOCK | O_NOFOLLOW` on Unix (and `FILE_FLAG_OPEN_REPARSE_POINT` / rejecting `FILE_TYPE_DISK != GetFileType(handle)` on Windows), then verifying `file.metadata()?.is_file()` and `len <= IMPORT_LIMIT` on the **opened handle** before reading.

---

### [MEDIUM] Win32 `WndProc`s in `shell.rs` Lack `catch_unwind` and Null-Check on `WM_DPICHANGED`; `pump_pending` Drops Thread Messages (`DnaCalc/platform/calc-platform-desktop/src/shell.rs:78-123,404-451`)

- **Failure Mechanism:**
  1. **Unwind across Win32 `WndProc`:** `window` (`shell.rs:78-101`) and `chain_window` (`shell.rs:103-123`) are `unsafe extern "system" fn` Win32 window procedures with no `std::panic::catch_unwind`. `window` calls panicking `RefCell::borrow()` on `Slot` (`:83, :92`) and invokes arbitrary `ObjectHandler` (`:85`, COM `WM_GETOBJECT`) and `CloseHandler` (`:94`, `WM_CLOSE` -> `App::may_close`). Any panic inside either handler (or nested `set_object_handler`/`set_close_handler` borrow conflict) aborts the process across the Win32 FFI boundary.
  2. **Null-pointer dereference on `WM_DPICHANGED`:** `chain_window` (`:107-108`) unconditionally executes `let frame = unsafe { &*(l as *const RECT) };` without checking `l == 0`. A synthetic `SendMessageW(hwnd, WM_DPICHANGED, 0, 0)` from an add-in or external tool causes an immediate null-pointer dereference (UB / access violation).
  3. **Dropped thread messages:** `pump_pending` (`:404-415`) pulls all thread messages (`PeekMessageW` with `hwnd = NULL`) including `WM_QUIT` and `WM_BACKGROUND`, and hands them to `TranslateMessage`/`DispatchMessageW`, silently discarding them. `pump_window_messages` (`:422-451`) stores non-timer thread messages in a local `held: Vec<MSG>` and re-posts them after the loop, so any unwind during `DispatchMessageW` drops `WM_QUIT` and `WM_BACKGROUND`.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/shell.rs:78-123` (`window`, `chain_window`), `404-415` (`pump_pending`), `422-451` (`pump_window_messages`)
- **Minimal Fix:**
  Wrap the bodies of `window` and `chain_window` in `catch_unwind` (falling back to `DefWindowProcW`), use `try_borrow()` on `Slot`, check `if l != 0` before dereferencing `l as *const RECT` in `WM_DPICHANGED`, and use a `Drop` guard in `pump_window_messages` (and `pump_pending`) to preserve and re-post `WM_QUIT` / `WM_BACKGROUND` thread messages.

---

### [MEDIUM] Cross-Platform `wry` WebView (`window/webview.rs` & `window/gtk/view.rs`) Security Gaps (`DnaCalc/platform/calc-platform-desktop/src/window/webview.rs:162-235`, `DnaCalc/platform/calc-platform-desktop/src/window/gtk/view.rs:23-29`)

- **Failure Mechanism:**
  1. **Unrestricted `blob:` navigation:** `window/webview.rs:214` handles `Navigation::Cancel` by returning `target.starts_with("about:") || target.starts_with("blob:")`. Any `blob:https://untrusted.example/...` URL is rejected by `decide_navigation` as `Cancel`, then **allowed** by line 214!
  2. **`None == None` IPC origin match & case-sensitive scheme:** `window/webview.rs:178` checks `if page_origin(&request.uri().to_string()) == own`. If `own` is ever `None` (e.g., an unrecognized/uppercase scheme like `DNACALC://...`, since `page_origin` at `:231` uses case-sensitive `strip_prefix(SCHEME)`), `None == None` evaluates **`true`**, accepting IPC from `about:`, `data:`, and `file:` documents.
  3. **Download escape when `proposed_name` is `None`:** In `window/webview.rs:190-197` (and identically on Windows in `webview.rs:505-518`), when `--save-dir` is active and `proposed_name(path)` returns `None`, the handler still returns `true` (on Unix) / leaves the download uncancelled (on Windows), allowing the download to proceed outside `folder`.
  4. **GTK clipboard permission ignores origin:** `WebView::allow_clipboard_read(&self, origin: &str)` (`window/webview.rs:94-97`) stores `origin`, then `window/webview.rs:222` collapses it to a boolean `self.clipboard.take().is_some()`, and `window/gtk/view.rs:23-29` grants `WebKitClipboardPermissionRequest` unconditionally without verifying `view.uri()` matches `origin`.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/window/webview.rs:94-97,175-198,206-222,230-235`
  - `DnaCalc/platform/calc-platform-desktop/src/webview.rs:500-522`
  - `DnaCalc/platform/calc-platform-desktop/src/window/gtk/view.rs:23-29`
- **Minimal Fix:**
  1. Restrict `:214` to `target == "about:blank"` or `page_origin(target).is_some_and(|o| Some(o) == own_for_nav)` (same-origin `blob:` only).
  2. Change `:178` to `own.as_ref().is_some_and(|own| page_origin(&request.uri().to_string()).as_ref() == Some(own))` and make `page_origin`'s `SCHEME` prefix check ASCII case-insensitive (`url.get(..SCHEME.len()).is_some_and(|s| s.eq_ignore_ascii_case(SCHEME))`).
  3. Return `false` (on Unix) / `args.SetCancel(true)` (on Windows) when `proposed_name` returns `None` under `save_downloads_to`.
  4. Pass the `Option<String>` origin into `window/gtk/view.rs::settle` and verify `view.uri()` matches `origin` before calling `request.allow()`.

---

### [MEDIUM] Non-RAII `HOLDING` / `ASKING` / `replaying` Flags (Including Nesting Clobber) and Unbounded `break_held` / Extra-Channel Maps (`DnaCalc/apps/dna-calc-desktop/src/app.rs:248,290-331,465-508`, `DnaCalc/apps/dna-calc-desktop/src/carrier.rs:178-182,221-225`, `DnaCalc/apps/dnacalc/src/serve.rs:875-892`)

- **Failure Mechanism:**
  1. **Flag clobber & unwind leak:** `wait_pump` (`app.rs:300-305`) writes `HOLDING.set(true); ... HOLDING.set(false);` without saving/restoring the prior value. If `wait_pump` runs while `ask_for_addin` (`:321`) already holds `HOLDING == true`, `wait_pump` clears `HOLDING` to `false` prematurely, allowing page messages to re-enter while the add-in's modal dialog is still active. Moreover, neither `wait_pump`, `ask_for_addin` (`:321-324`), `deliver_held` (`:496-507`), nor `com.rs:189-198,202-254` (`ribbon_busy`) uses an RAII `Drop` guard; any caught panic leaves `HOLDING`/`ASKING`/`replaying`/`ribbon_busy` permanently stuck `true`, deadlocking ticks (`:719`) or message replay forever.
  2. **Unbounded queues & channels:** `break_held: RefCell<VecDeque<String>>` (`app.rs:248,467,526,549`) has no count or byte cap; while paused in VBA break mode or `HOLDING`, arbitrary page messages (including multi-MB base64 payloads) accumulate without bound. Similarly, `SkinCarrier::open_extra` / `handle_message` (`carrier.rs:178-182,221-225`) and `dnacalc serve`'s `Owner::channel_text` (`serve.rs:875-892`) allocate a full `WireSession` / `HostSession` for every distinct `u32` channel ID with no maximum channel cap.
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:248-249,290-331,465-508,719`
  - `DnaCalc/apps/dna-calc-desktop/src/carrier.rs:178-182,221-225`
  - `DnaCalc/apps/dnacalc/src/serve.rs:875-892`
- **Minimal Fix:**
  Introduce a small `struct CellGuard<'a, T: Copy>(&'a Cell<T>, T)` (and TLS equivalent) that saves the previous value on creation and restores it in `Drop` for `HOLDING`, `ASKING`, `replaying`, and `ribbon_busy`. Cap `break_held` (e.g., max 256 messages / 32 MiB total) and cap auxiliary `extras` / `conn.channels` (e.g., max 32 open channels per connection/carrier).

---

### [MEDIUM] Loopback Slowloris Exhaustion in `read_header` / `answer_post` (`DnaCalc/platform/calc-platform-desktop/src/loopback.rs:28-39,120-121,184-201`, `DnaCalc/apps/dnacalc/src/serve.rs:321-323`)

- **Failure Mechanism:**
  `loopback::read_header` (`loopback.rs:28-39`) sets a 10-second per-`read` timeout (`:29`) and reads HTTP headers **1 byte at a time** up to `MAX_HEADER = 16 KiB` (`:33-37`) with no overall header deadline. Likewise, `answer_post` (`:120-121`) reads up to `MAX_BODY = 1 MiB` with no overall body deadline. A local client sending 1 byte every 9 seconds holds a request thread for `16,384 × 9 s ≈ 41 hours` during header reading alone. Because `LoopbackDoor::open` (`loopback.rs:194`) caps concurrent requests at `MOST_AT_ONCE = 32`, 32 slow connections permanently lock out the user's legitimate AI agent. (In `dnacalc serve`, each slow connection also ties up a 256 MiB-stack thread.)
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/loopback.rs:12-18,28-39,120-121,184-201`
  - `DnaCalc/apps/dnacalc/src/serve.rs:321-323`
- **Minimal Fix:**
  Enforce a cumulative wall-clock deadline (`Instant::now() + Duration::from_secs(10)` for headers and `30` for bodies) by updating `stream.set_read_timeout(Some(remaining))` on each iteration and failing once the deadline expires.

---

### [MEDIUM] Synchronous CPU & Memory Amplification on `/characters?` Glyph Rasterization (`DnaCalc/platform/calc-platform-desktop/src/characters.rs:44-149`, `DnaCalc/platform/calc-platform-desktop/src/webview.rs:394-398`, `DnaCalc/apps/dnacalc/src/serve.rs:372-378`)

- **Failure Mechanism:**
  `calc_glyphs::Wanted::parse` (`calc-glyphs/src/set.rs:72-73,90-92`) permits `pixels <= 600` and up to `512` characters per request. In `characters::draw` (`characters.rs:141-149`), `Canvas::new` allocates a `3024 × 2424 × 4` byte (`~29.3 MiB`) GDI DIB (`width = em * 5 + 24`, `height = em * 4 + 24`), and then for each of the 512 characters `Canvas::glyph` (`:90-107`) allocates a `Vec<[u8; 3]>` of `7.33 million` pixels (`~22 MiB`) and scans every pixel (`~3.75 billion` pixel iterations and `~11.2 GiB` of transient allocations in one call). On Windows WebView2 (`webview.rs:394-398`), this runs synchronously on the STA UI thread inside `WebResourceRequested`, freezing the entire application for seconds per request (and on `dnacalc serve`, `serve.rs:372-378`, a single request spikes CPU/RAM).
- **Code Reference:**
  - `DnaCalc/crates/calc-glyphs/src/set.rs:72-73,83-94` (`Wanted::parse`)
  - `DnaCalc/platform/calc-platform-desktop/src/characters.rs:44-107,141-149` (`Canvas::new`, `Canvas::glyph`, `draw`)
  - `DnaCalc/platform/calc-platform-desktop/src/webview.rs:394-398`
  - `DnaCalc/apps/dnacalc/src/serve.rs:372-378`
- **Minimal Fix:**
  1. Reuse a single scratch `Vec<[u8; 3]>` (or compute the ink bounding box directly over `pixels: &[u32]` without allocating the full-canvas `levels` buffer at all, trimming before allocating!).
  2. Enforce a total pixel budget on `Wanted::parse` / `characters::draw` (e.g., `(pixels as usize)^2 * characters.len() <= 32_000_000`, so `size=600` allows at most ~88 chars rather than 512, while normal 10–24 px worksheet fonts still allow 512 chars).

---

### [MEDIUM] Predictable Temporary Filename & Symlink-Following Write in `write_replacing` (`DnaCalc/apps/dna-calc-desktop/src/app/files.rs:216-225`)

- **Failure Mechanism:**
  `write_replacing` constructs the deterministic path `<path>.dnacalc-saving` and writes to it with `std::fs::write(&temporary, bytes)` (which uses `O_CREAT | O_TRUNC`, following symlinks and clobbering existing files). When saving a workbook in a shared or untrusted directory (e.g., `/tmp`, shared Downloads, multi-user network folder), a pre-existing symlink at `<path>.dnacalc-saving` redirects the write to an arbitrary victim-writable file; concurrent saves to the same workbook also clobber each other's temporary file.
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-desktop/src/app/files.rs:216-225` (`write_replacing`)
- **Minimal Fix:**
  Generate a unique random suffix (using `getrandom` or `loopback::secret`), open the temp file with `OpenOptions::new().write(true).create_new(true)` (adding `O_NOFOLLOW` on Unix), write + `sync_data`, and then rename over `path` (cleaning up on error).

---

### [MEDIUM] Unbounded `mpsc::channel()` and Thread-Spawn Panic in `StreamWire` (`DnaCalc/platform/calc-platform-desktop/src/surrogate.rs:52-75`)

- **Failure Mechanism:**
  `StreamWire::new` (`surrogate.rs:52-75`) spawns a background reader thread (`surrogate-wire`) pushing 64 KiB `Vec<u8>` chunks into an **unbounded** `mpsc::channel()` (`:53`), and calls `.expect("a thread for the surrogate's pipe")` (`:69`) which panics if the OS refuses thread creation. Because the surrogate hosts untrusted/faulty third-party XLL add-ins (with `LIMIT = 512 MiB` in OneCalc), a runaway or compromised surrogate writing continuously to stdout causes the reader thread to buffer unbounded memory in the controller process even when the controller is not calling `receive()` (e.g., after a call times out).
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/surrogate.rs:52-75` (`StreamWire::new`)
- **Minimal Fix:**
  Replace `mpsc::channel()` with `mpsc::sync_channel(64)` (providing natural OS pipe backpressure at ~4 MiB without breaking frame delivery) and return `Result<Self, String>` from `StreamWire::new` instead of `.expect(...)`.

---

### [MEDIUM] `task_pane.rs` Missing `atl.dll` Null Check, Ignored `AtlAxWinInit` Failure, and Positive Win32 Error Returned as HRESULT (`DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:63-79,82-84,120-122`)

- **Failure Mechanism:**
  1. `atl()` (`task_pane.rs:63-79`) calls `LoadLibraryExW(w!("atl.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32)` and passes `atl` directly to `GetProcAddress(atl, ...)` without checking `atl.is_null()`. On Windows, passing `NULL` as `HMODULE` to `GetProcAddress` queries the main executable module rather than failing cleanly.
  2. Line 73 calls `AtlAxWinInit()` and discards its `BOOL` return value; if initialization returns `0`, `TaskPane::new` still attempts to attach the control.
  3. `TaskPane::new` documents `Err` as an `HRESULT` (`task_pane.rs:83`), and `NativePanes::create` (`apps/dna-calc-desktop/src/app/native_panes.rs:92-93`) propagates that `i32` directly to `calc-com-host`'s COM `ICTPFactory::CreateCTP` implementation. Yet line 121 returns `Err(unsafe { GetLastError() } as i32)`, which is a **positive** Win32 error code (e.g., `5`, `1400`) rather than a negative `HRESULT_FROM_WIN32` (`0x8007_0000 | (code & 0xFFFF)`). COM callers checking `SUCCEEDED(hr)` (`hr >= 0`) misinterpret a `CreateWindowExW` failure as success (or return a corrupt success HRESULT with null output).
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:63-79` (`atl`), `82-84,120-122` (`TaskPane::new`)
  - `DnaCalc/apps/dna-calc-desktop/src/app/native_panes.rs:91-97` (`NativePanes::create`)
- **Minimal Fix:**
  In `atl()`, return `Err(E_FAIL)` if `atl.is_null()` or if `AtlAxWinInit() == 0` (and cache the loaded function pointer with `OnceLock` instead of leaking a `LoadLibraryExW` refcount per pane). At line 121, convert the Win32 error to an HRESULT: `let code = unsafe { GetLastError() }; return Err(if code == 0 { E_FAIL } else { (0x8007_0000u32 | (code & 0xFFFF)) as i32 });`.

---

### [LOW] macOS `Shell::drop` Leaves `NSApplication`/`NSWindow` Delegates Set; GTK File Dialogs Leak Toplevel Windows (`DnaCalc/platform/calc-platform-desktop/src/window/mac/shell.rs:111,127,167-172`, `DnaCalc/platform/calc-platform-desktop/src/window/gtk/dialogs.rs:18-21,32-57,110-118`)

- **Failure Mechanism:**
  1. On macOS (`window/mac/shell.rs:111,127,167-172`), `Shell::new` registers `self.delegate` on both `NSApplication::sharedApplication` and `self.window`, but `Shell::drop` closes the window and drops `self.delegate` without calling `self.window.setDelegate(None)` and `NSApplication::sharedApplication(main_thread()).setDelegate(None)`. If the process creates another `Shell` or processes AppKit events after `Shell` drops, `NSApplication`'s unretained delegate reference is left cleared/stale.
  2. On Linux GTK (`window/gtk/dialogs.rs:18-21,32-57,110-118`), `open_file` and `save_file_named` create a `gtk::FileChooserDialog` and call `ask(&dialog)` which only calls `dialog.hide()` (`:116`), never calling `unsafe { dialog.destroy() }` (unlike `boxed()` at `:158`). Because GTK holds a global toplevel list reference to every undestroyed `GtkWindow`, each open/save dialog leaks a native GTK window for the lifetime of the process.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/window/mac/shell.rs:111,127,167-172`
  - `DnaCalc/platform/calc-platform-desktop/src/window/gtk/dialogs.rs:18-21,32-57,110-118,158`
- **Minimal Fix:**
  In `mac/shell.rs::Drop`, call `self.window.setDelegate(None)` and `NSApplication::sharedApplication(main_thread()).setDelegate(None)` before dropping `self.delegate`. In `gtk/dialogs.rs`, destroy the `FileChooserDialog` via a `Drop` guard (calling `unsafe { dialog.destroy() }`) on exit from `open_file` and `save_file_named`.

---

### [LOW] Non-CSPRNG `surrogate::random_bits` and Duplicate `Sec-Fetch-Site` Header Blind Spot in `serve.rs` (`DnaCalc/platform/calc-platform-desktop/src/surrogate.rs:204-218`, `DnaCalc/apps/dnacalc/src/serve.rs:329-338,360`)

- **Failure Mechanism:**
  1. `surrogate::random_bits()` (`platform/calc-platform-desktop/src/surrogate.rs:204-218`) constructs the 128-bit `Incarnation` token by hashing wall-clock nanoseconds and PID with `std::collections::hash_map::RandomState` (SipHash-1-3, not a CSPRNG), even though `getrandom` is already a crate dependency used by `loopback::secret()` (`loopback.rs:21-25`).
  2. In `apps/dnacalc/src/serve.rs:329-338, 360`, `get("sec-fetch-site")` returns `None` when a header appears more than once, so `!matches!(get("sec-fetch-site"), Some("cross-site"))` allows a request containing two `Sec-Fetch-Site: cross-site` headers. (Mitigated in practice by the 256-bit capability token, exact `Host`, and `origin_count == 0 || get("origin") == Some(...)`.)
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/surrogate.rs:204-218`
  - `DnaCalc/apps/dnacalc/src/serve.rs:329-338,360`
- **Minimal Fix:**
  Fill `[u8; 16]` with `getrandom::fill` in `surrogate::random_bits()` (falling back only if desired, or returning `Result`), and in `serve.rs:360` reject whenever **any** `Sec-Fetch-Site` header equals `"cross-site"` (or when more than one `Sec-Fetch-Site` header is present).

---

### [LOW] `calc-form-pane` Self-Referential COM Cycle and Unchecked Pixel/Timer Multiplications (`DnaCalc/crates/calc-form-pane/src/control.rs:127,145`, `DnaCalc/crates/calc-form-pane/src/window.rs:244-245,335-336`)

- **Failure Mechanism:**
  1. `Control_Impl::activate` (`control.rs:127`) stores `Some(self.to_interface())` (a strong `IOleInPlaceActiveObject` COM reference back to `Control`) inside `self.pane.site.active`, forming a strong cycle (`Control -> Rc<Pane> -> Site -> IOleInPlaceActiveObject -> Control`). If an OLE container releases `Control` without first calling `InPlaceDeactivate`, `Close`, or `SetClientSite(None)`, both `Control` and its child `HWND` leak permanently.
  2. `window.rs:335` computes `(points * dpi).div_ceil(72)` and `window.rs:245` computes `delay as u32 * 5` with unchecked integer multiplication, which panics in debug / wraps in release on extreme form dimensions or repeat delays.
- **Code Reference:**
  - `DnaCalc/crates/calc-form-pane/src/control.rs:127,145`
  - `DnaCalc/crates/calc-form-pane/src/window.rs:244-245,335-336`
- **Minimal Fix:**
  Avoid caching a strong self-reference in `Site::active` (or break it on `WM_NCDESTROY` in `window.rs:495-500`), and use `checked_mul` / `saturating_mul` in `window.rs:245,335`.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calc-com-host` ActiveX `TaskPanes::create` Filtering & HRESULT Handling:**
   - `platform/calc-platform-desktop/src/task_pane.rs:84-94` instantiates arbitrary in-process COM controls via `CLSIDFromString` / `CLSIDFromProgID` + `CoCreateInstance(..., CLSCTX_INPROC_SERVER)`. It assumes `calc-com-host` (`crates/calc-com-host/src/office/panes.rs`) enforces any ProgID/CLSID allowlist or denylist (e.g., blocking `Shell.Explorer.2`) and checks `hr < 0` on the returned `Err(i32)`.
2. **`calc-host` / `calc-skin-host` `FormulaPolicy` Initialization on Macro-Created Workbooks:**
   - `apps/dna-calc-desktop/src/app.rs:441-446` (`follow_shown_workbook`) attaches `ThreadedFetch` and `LocalFiles` to newly shown workbooks created by macros without calling `session.set_formula_policy(...)`. Since `FormulaPolicy::default()` is `FormulaPolicy::unguarded()` (`crates/calc-host/src/formula_policy.rs:21-27`), `app.rs` assumes `calc-host` / `calc-skin-host` explicitly sets `FormulaPolicy::for_workbook_level(...)` on every macro-opened/created workbook before it is shown.
3. **`calc-skin-host` MCP Agent Tool Authorization & `Asked::Last` Termination Contract:**
   - `platform/calc-platform-desktop/src/loopback.rs:127-146` and `apps/dna-calc-desktop/src/agent_door.rs:56-66` assume `SkinHost::agent_message(&message, /* last = */ true)` (`crates/calc-skin-host/src/agent/`) **never** returns `AgentReply::Later` when `last == true`; otherwise `answer_post` loops indefinitely (100 ms sleep loop) holding the request thread open.
   - `loopback.rs`, `agent_door.rs`, and `serve/agent.rs` also assume `calc-skin-host`'s MCP agent cannot mutate workbook cells directly without user approval and enforces all JSON-RPC payload/tool bounds.
4. **`calc-xll-host::dispatch` Unwind Safety in `MdCallBack12`:**
   - Both `apps/dna-calc-desktop/src/main.rs:62-69` and `apps/dna-onecalc-desktop/src/main.rs:15-22` export `pub unsafe extern "system" fn MdCallBack12` forwarding directly to `calc_xll_host::dispatch(...)` without a `catch_unwind` wrapper, assuming `calc_xll_host::dispatch` catches all Rust panics internally before returning across the C/XLL ABI.
5. **`calc-host-vba::macro_files::MacroFiles::plan` Mount Containment Under `--sandbox`:**
   - `apps/dnacalc/src/sandbox.rs:163-190,266-267` grants Landlock `READ` (including `EXECUTE`) or `READ | WRITE` rules to every directory returned by `mounts::plan(&cli, Some(&answers))?.directories()`. It assumes `calc-host-vba`'s `MacroFilePlan::directories()` never inadvertently includes `/`, `/home`, or broad system writable trees, and validates `--mounts` paths cleanly before confinement.
6. **`calc-surrogate-wire` Frame Length & Out-of-Order Callback Validation:**
   - `apps/dna-onecalc-desktop/src/surrogate.rs:53,237,544` sets `LIMIT = 512 MiB` and assumes `calc-surrogate-wire`'s `ControllerLink` / `SurrogateLink` reject oversized frames before pre-allocating buffers and reject unsolicited `Incoming::Callback` frames when no parent request is active (and enforce incarnation matching on every frame).
7. **`dna-calc-preview` / `dna-kit` Page-Side Validation of `desktop-bridge.js` & `office-frame.html`:**
   - `desktop-bridge.js:121-134,276-294` dispatches `dnacalc-desktop-open`, `dnacalc-desktop-close`, and `hostDesktop.look` (`root.style.cssText = look.style`) without validating event origins (relying on the host WebView / WebSocket carrier). Pass 3 should cross-check `office-frame.html` and `dna-grid` DOM sinks against the WebView2 origin/navigation findings above.
