# Pass 3 — Concurrency, Async & Cross-Boundary Audit: Seam 3E (Cross-Platform App, Skin Wire, Desktop WebView, Loopback/MCP Servers, JS/Office.js & Feature-Unification Seam)

**Audit Baseline Date:** 2026-12-25  
**Scope:** Cross-crate verification of `calc-platform-desktop`, `dna-calc-desktop`, `dna-onecalc-desktop`, `dnacalc`, `calc-skin-host`, `calc-skin`, `dna-calc-preview*`, `dna-kit`, `dna-grid`, `dna-ext-sdk`, `calc-js-host`, `calc-office-js`, `calc-host`, `calc-host-vba`, `calc-com-host`, `calc-form-drawing`, `calc-chart-render`, `calc-surrogate-wire`, and workspace Cargo feature unification.

**Inputs Verified:** Pass 2 Cross-Crate Assumptions and findings from `p2-06-host-vba-js.md`, `p2-07-desktop-platform-servers.md`, `p2-08-skins-ui-rendering.md`, and `p2-16-tooling-deps-pins.md`.

**Finding Summary:** `0 CRITICAL` | `6 HIGH` | `3 MEDIUM` | `0 LOW` (**9 total verified cross-boundary findings**)

---

## Findings

### [HIGH] `dnacalc --sandbox` Exposes `$HOME`, Workbook/`--dialog-answers` Parent Directories, Non-`C:` `/` Mounts & `W+X` `drive_c` to Landlock (`DnaCalc/crates/calc-host-vba/src/macro_files.rs:186-200,244,247-274,414-487`, `DnaCalc/apps/dnacalc/src/sandbox.rs:32-43,163-190`)

- **Failure Mechanism:**
  `apps/dnacalc/src/sandbox.rs:163-190` grants Linux Landlock `READ` (`EXECUTE | READ_FILE | READ_DIR`) or `READ | WRITE` (`EXECUTE | READ_FILE | READ_DIR | WRITE_FILE | REMOVE_DIR | REMOVE_FILE | MAKE_DIR | MAKE_REG | MAKE_SOCK | MAKE_FIFO | MAKE_SYM | REFER | TRUNCATE`) on every directory returned by `MacroFilePlan::directories()` (`apps/dnacalc/src/mounts.rs:8-20`). Tracing `MacroFiles::plan()` → `windows_plan()` in `crates/calc-host-vba/src/macro_files.rs` proves four concrete confinement escapes under `dnacalc run --sandbox`:
  1. **Full `$HOME` exposed `READ | WRITE | EXECUTE` under `--sandbox --macro-level unguarded`:** When `--mounts` is omitted (or `~/.config/dnacalc/mounts.toml` does not exist), `macro_files.rs:414` computes `let whole_home = self.unguarded || !self.confined;`. Under `--sandbox --macro-level unguarded` (`confined = true, unguarded = true`, which is required to load native add-ins inside the sandbox), `whole_home` evaluates **`true`**. `built_in()` (`:247-274`) then mounts the user's entire `$HOME` directory (`Mode::ReadWrite`), granting sandboxed native code Landlock read/write/execute access to `~/.ssh`, `~/.gnupg`, `~/.bashrc`, `~/.profile`, and `~/.config/dnacalc/rclone.conf`.
  2. **Root filesystem `/` mount bypass & ambient `mounts.toml` pickup:** `add_mount()` (`:186-193`) rejects `host.parent().is_none()` (`/`) **only** when `mount.windows` is `"C:"`; any other drive letter (`D:\`, `Z:\`) or UNC share mapping to `/` passes validation and grants Landlock `READ | WRITE` on the entire root filesystem. Additionally, `read_config()` (`:131-156`) silently loads `$XDG_CONFIG_HOME/dnacalc/mounts.toml` even under `--sandbox` when `--mounts` was not passed.
  3. **Parent-directory over-broadening for the workbook and `--dialog-answers` files:** When the workbook (`:429-449`) or any file listed in `--dialog-answers` (`:451-487`) falls outside an existing mount, `windows_plan()` adds the file's **entire parent directory** (e.g., `/tmp`, `/home/user`, `/etc`) into `directories` (as `Mode::ReadWrite` for unguarded workbooks and save-picked files, or `Mode::Read` otherwise), exposing every sibling file in that directory to Landlock.
  4. **`W+X` on `$XDG_DATA_HOME/dnacalc/drive_c` and all writable mounts:** `built_in()` (`:244`) unconditionally inserts `drive_c` as `Mode::ReadWrite` (even under `--sandbox --macro-level guarded`, and without canonicalizing `private`), and `sandbox.rs:170` unconditionally sets `READ | WRITE` where `READ` includes `EXECUTE` (`:32`). Native add-ins can write and `dlopen`/`execve` arbitrary binaries inside any writable mount.
- **Code Reference:**
  - `DnaCalc/crates/calc-host-vba/src/macro_files.rs:131-156` (`config_path`, `read_config`), `:186-201` (`add_mount`), `:244-279` (`built_in`), `:414-487` (`windows_plan`).
  - `DnaCalc/apps/dnacalc/src/mounts.rs:8-21` (`plan`).
  - `DnaCalc/apps/dnacalc/src/sandbox.rs:32-43` (`READ`, `WRITE`), `:163-190` (`restrict`), `:266-267` (`prepare`).
- **Minimal Fix:**
  Under `self.confined == true`: (a) force `whole_home = false` so `$HOME` is never auto-mounted; (b) require explicit `--mounts` instead of reading ambient `~/.config/dnacalc/mounts.toml`; (c) reject `host.parent().is_none()` (`/`) for **all** mount paths in `add_mount`; (d) register Landlock `PATH_BENEATH` rules on individual workbook/picked files (not their parent directories) where Landlock permits, or require explicit mounts; and (e) drop `EXECUTE` from writable mounts in `sandbox.rs:170` (granting `EXECUTE` only on explicit read-only library/addin directories).

---

### [HIGH] `dnacalc serve` Global Unscoped `Policy::forms` Channel, Cross-Tab Form Hijacking/Misrouting & Owner-Thread Modal Deadlock Blocking All Tabs and Agents (`DnaCalc/apps/dnacalc/src/serve.rs:144-147,711-746,898,1077,1100,1196-1205`, `DnaCalc/apps/dnacalc/src/serve/userforms.rs:40-73`, `DnaCalc/apps/dnacalc/src/serve/agent.rs:14-25`)

- **Failure Mechanism:**
  Tracing the concurrency architecture across `serve.rs`, `serve/userforms.rs`, and `serve/agent.rs` reveals that while lock ordering between `Policy::owner`, `Policy::forms`, and `PAGE_LETTERS` has no mutex deadlock cycle (each `Mutex` is cloned/released before channel sends or I/O), the channel design suffers from two severe cross-connection and blocking hazards:
  1. **Cross-tab UserForm input hijack and outlet misrouting:** `Policy::forms` (`serve.rs:146`) is a single process-wide `Mutex<mpsc::Sender<String>>` shared across every browser WebSocket connection without tagging connection `id` (`serve.rs:1202`). Meanwhile, `Owner::channel_text` (`serve.rs:898`) globally overwrites the single `BrowserForms` outlet (`self.forms.set_outlet(outlet)`) whenever *any* tab sends a skin message.
     - If tab A triggers a scheduled macro (`run_due_vba_macro`, `serve.rs:1100`) or an add-in macro (`run_addin_macros`, `serve.rs:1077`) that displays a UserForm after tab B sent the last message (or disconnected), the UserForm renders on tab B (wrong tab) or fails immediately with `"the browser page closed"`.
     - While tab A has a modal UserForm open, any `@form\u{2}...` frame sent by tab B is delivered directly into tab A's modal UserForm (`userforms.rs:66-67`).
  2. **Modal UserForm starves all other browser tabs and hangs MCP HTTP agent threads indefinitely:** When a modal UserForm runs on the single `dnacalc-runtime` owner thread, `SocketLink::wait()` (`userforms.rs:60-73`) blocks the owner thread in a `recv_timeout(250ms)` loop until the form closes or its outlet disconnects (`self.outlet.send(Out::Probe)`). During this entire interval, `Owner::run` (`serve.rs:711-725`) never reads `inbox` (`ToOwner`):
     - Every other tab's `ToOwner::Text` and `ToOwner::Leave` messages accumulate unboundedly in `inbox`, leaking closed workbook sessions until the modal form exits.
     - Every MCP agent request in `serve/agent.rs:18-20` sends `ToOwner::Agent` and blocks indefinitely in `answer.recv()` with **no timeout** and **no client-disconnect (`gone`) check**, pinning 256 MiB-stack `dnacalc-browser` threads even after the HTTP client hangs up.
- **Code Reference:**
  - `DnaCalc/apps/dnacalc/src/serve.rs:143-147` (`Policy::owner`, `Policy::forms`), `:711-746` (`Owner::run`, `serve_forms`), `:893-903` (`set_outlet`), `:1077` (`run_addin_macros`), `:1100` (`run_due_vba_macro`), `:1196-1205` (`relay`).
  - `DnaCalc/apps/dnacalc/src/serve/userforms.rs:40-73` (`set_outlet`, `SocketLink::wait`).
  - `DnaCalc/apps/dnacalc/src/serve/agent.rs:14-26` (`agent::connection`).
- **Minimal Fix:**
  1. Change `Policy::forms` to `mpsc::Sender<(u64, String)>` carrying the WebSocket connection `id`, bind `SocketLink` to the specific owning `(id, outlet)` of the active workbook's connection (updated for scheduled/add-in macros from `self.active`), and filter/discard `@form` inputs from non-owning connections during modal waits.
  2. In `serve/agent.rs:20`, use `answer.recv_timeout(Duration::from_millis(250))` in a loop that checks `gone(&stream)` or returns `Posted::Later { seconds: 1 }` / HTTP 503 when the owner thread is occupied by a modal dialog.

---

### [HIGH] 60-Byte WebSocket / Bridge CPU Hang & Multi-GiB OOM DoS in `PageLetters::tell` / `LetterWidths::read` (`DnaCalc/crates/calc-form-drawing/src/lib.rs:241-245`, `DnaCalc/apps/dnacalc/src/serve.rs:1198-1201`, `DnaCalc/crates/calc-vba/src/calcforms/message_link.rs:30-31`)

- **Failure Mechanism:**
  Both `dnacalc serve` (`serve.rs:1198-1200`, directly inside `relay` on the WebSocket thread before touching `to_owner`) and `dna-calc-desktop` (`apps/dna-calc-desktop/src/app.rs:482-484` → `MessageLink::take` → `PageLetters::tell`) pass untrusted `@form\u{2}letters\t<json>` payloads into `LetterWidths::read` (`crates/calc-form-drawing/src/lib.rs:241-245`):
  ```rust
  let told: Told = serde_json::from_str(told).map_err(|error| error.to_string())?;
  let letters: Vec<char> =
      told.ranges.iter().flat_map(|[first, last]| *first..=*last).filter_map(char::from_u32).collect();
  ```
  There is no upper bound on `told.ranges.len()`, `last - first`, total `letters.len()`, or `told.tables.len()`:
  - A ~60-byte message `@form\u{2}letters\t{"ranges":[[0,4294967295]],"tables":[],"faces":[]}` iterates `0..=u32::MAX` (**4.29 billion iterations**) synchronously, hanging `dna-calc-desktop`'s STA UI thread or a `dnacalc serve` worker thread for seconds.
  - A ~12 KB message repeating `[0,1114111]` 1,000 times allocates `> 4.4 GiB` in `Vec<char>`, immediately OOM-aborting the host process.
  - Furthermore, in `dnacalc serve`, `PAGE_LETTERS` is a single process-wide static (`calc-form-drawing/src/lib.rs:306`), allowing any connection to overwrite glyph metrics for all other connections.
- **Code Reference:**
  - `DnaCalc/crates/calc-form-drawing/src/lib.rs:230-266` (`Told`, `LetterWidths::read`), `:306-319` (`PAGE_LETTERS`, `PageLetters::tell`).
  - `DnaCalc/apps/dnacalc/src/serve.rs:1198-1201`.
  - `DnaCalc/crates/calc-vba/src/calcforms/message_link.rs:30-31`.
- **Minimal Fix:**
  In `LetterWidths::read`, reject any range with `first > last` or `last > 0x10_FFFF`, cap `told.ranges.len() <= 256`, compute total code point count with `checked_add` capped at e.g. `65_536` *before* allocating `letters`, and cap `told.tables.len() <= 256` and `told.faces.len() <= 256`.

---

### [HIGH] Symlink Traversal & Infinite-Recursion Stack Overflow in Desktop Unpacked Office Add-in Loader (`DnaCalc/apps/dna-calc-desktop/src/office.rs:33,47-73`)

- **Failure Mechanism:**
  While auditing `calc-office-js` manifest callers across desktop and server hosts, `apps/dna-calc-desktop/src/office.rs:47-73` (`gather`) was found to directly contradict its own security comment (`:47`: *"Links are not followed."*):
  - Line 53 calls `let what = entry.metadata().map_err(failed)?;`. In Rust's `std::fs`, `DirEntry::metadata()` **follows symlinks** (only `entry.file_type()` and `std::fs::symlink_metadata()` avoid following symlinks).
  - **Symlink escape / arbitrary host file read:** An unpacked Office Add-in folder containing a symlink (e.g., `secret.txt -> ~/.ssh/id_rsa` or `/etc/passwd`) causes `gather()` to read the target via `std::fs::read(entry.path())` (`:69`) into the add-in's `files` map, exposing the file's contents inside the sandboxed Office Add-in iframe via `office-frame.html`.
  - **Infinite recursion stack overflow:** A directory symlink cycle (e.g., `loop -> .`) recurses unconditionally in `gather()` (`:59`) with no depth limit until the desktop STA thread stack-overflows and aborts.
  - Additionally, `office::files` (`:33`) calls `std::fs::read(place)` with no pre-read size cap (allowing multi-GiB OOM before `archive_files` checks `LIMITS`), and `:61` uses unchecked `*bytes += what.len()`.
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-desktop/src/office.rs:31-45` (`files`), `:47-73` (`gather`).
- **Minimal Fix:**
  Use `let kind = entry.file_type().map_err(failed)?;` and explicitly skip `kind.is_symlink()`; enforce a recursion depth cap (`depth <= 32`); use `bytes.saturating_add(...)` against `MOST_BYTES` using `symlink_metadata`; and cap the initial file read in `files(place)` via `File::open` + `Read::take(MOST_BYTES + 1)`.

---

### [HIGH] `FormulaPolicy` & MOTW Bypass on `Workbooks.Add(Template:=...)` and Pre-Clamp `Workbook_Open` Window (`DnaCalc/crates/calc-host/src/automation/books.rs:1254-1258,1317-1331`, `DnaCalc/crates/calc-host-vba/src/book.rs:272-318`, `DnaCalc/crates/calc-skin-host/src/macros.rs:206-228`, `DnaCalc/apps/dna-calc-desktop/src/app.rs:435-449`)

- **Failure Mechanism:**
  Verifying `p2-07` Cross-Crate Assumption #2 shows that while `shown_workbook.rs:232` → `take_in_opened_by_macro` (`macros.rs:214`) *does* call `set_formula_policy` before `follow_shown_workbook()` (`app.rs:444-445`) attaches `ThreadedFetch` and `LocalFiles`, three concrete policy-propagation flaws break the invariant across `calc-host` ↔ `calc-host-vba` ↔ `calc-skin-host` ↔ `dna-calc-desktop`:
  1. **`Workbooks.Add(Template:=...)` loses `file_location`, defaults to `FileOrigin::Local`, and grants `FormulaPolicy::unguarded()`:** Unlike `books_open` (`books.rs:1295`) and `books_open_text` (`:1310`), `books_add` (`:1256-1258`) never calls `self.opened_from(id, path)` or records the template's `FileOrigin`. When the created workbook is first shown, `take_in_opened_by_macro` (`macros.rs:207-214`) sees `place == None`, defaults `origin` to **`FileOrigin::Local`** (`:209`), skips MOTW/Network blocking, and applies the desktop default policy (`set_formula_policy(for_workbook_level(level))`). Under `Unguarded` default settings, an Internet-origin template (`ZoneId=3`) opened via `Workbooks.Add(Template:=...)` receives full `Unguarded` `ThreadedFetch` + `LocalFiles` when `follow_shown_workbook()` runs.
  2. **`Workbook_Open` executes under `FormulaPolicy::unguarded()` before `make_workbook` clamps policy:** `Factory::create` (`book.rs:272`) constructs `HostSession` with `FormulaPolicy::default()` (`Unguarded`) and invokes `session.notify_workbook_open()` (`:316`) *before* returning `id` to `make_workbook` (`books.rs:1323-1329`), where `session.set_formula_policy(reach)` finally executes. Unless `grant == Some(VbaPolicy::Guarded)` (`calc-host-vba/src/lib.rs:895-898`), formulas/RTD/external links evaluated during `Workbook_Open` run unguarded.
  3. **Capability-grant leakage and level escalation:** `make_workbook` (`books.rs:1328`) copies the entire `reach: FormulaPolicy` — including any per-workbook `Capability` grants (`FsRead`/`Network`) — onto the newly opened workbook. Conversely, if a restricted (`Off`/`Guarded`, e.g., Internet-origin) workbook opens a child workbook while the global desktop default is `Unguarded`, `take_in_opened_by_macro` (`macros.rs:211-214`) overwrites the child's clamped `FormulaPolicy` with the global `Unguarded` level.
- **Code Reference:**
  - `DnaCalc/crates/calc-host/src/automation/books.rs:1254-1258` (`books_add`), `:1317-1331` (`make_workbook`).
  - `DnaCalc/crates/calc-host-vba/src/book.rs:272-318` (`Factory::create`).
  - `DnaCalc/crates/calc-skin-host/src/macros.rs:206-228` (`take_in_opened_by_macro`).
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:435-449` (`follow_shown_workbook`).
- **Minimal Fix:**
  Pass `FormulaPolicy::from_level(reach.level())` (stripping per-workbook capability grants) into `BookFactory` so `Factory::create` installs it on `session` *before* `notify_workbook_open()`. Record the template's source path/origin for `Workbooks.Add(Template:=...)` (or treat `place == None` from `Add(Template:=...)` as `FileOrigin::Unknown`). In `take_in_opened_by_macro`, clamp `FormulaPolicy` to `min(existing.level(), choice.policy.level())` rather than escalating above the caller's clamped level.

---

### [HIGH] `SkinHost::form_input_came` Falls Through Busy Guard Into Panicking `.borrow()`, Plus `App::tick_server` Holds `self.skin.borrow()` Across COM/WebView `post_to` Calls (`DnaCalc/crates/calc-skin-host/src/lib.rs:944-959`, `DnaCalc/apps/dna-calc-desktop/src/app.rs:482-492,796-800`, `DnaCalc/apps/dna-calc-desktop/src/app/closing.rs:112-129`)

- **Failure Mechanism:**
  Cross-boundary STA re-entrancy tracing between `dna-calc-desktop` and `calc-skin-host` confirms that while `Connection::enter()` (`calc-skin-host/src/lib.rs:2395-2403`) and `surfaces::run()` properly guard packet re-entry and drop borrows before running continuations (`waiting_macro.rs:602,618,633`, `office_panes.rs:226,306`), three concrete re-entrancy panic paths remain:
  1. **`SkinHost::form_input_came` panics when `self.state` is busy (`calc-skin-host/src/lib.rs:944-959`):** Line 945 calls `waiting_macro::resume_form(&self.state)` (`waiting_macro.rs:672`), which carefully uses `host.try_borrow_mut()` and returns `false` if `self.state` is already mutably borrowed. Immediately afterward, `form_input_came` falls through to line 951 `let state = self.state.borrow();` (and line 958 `self.state.borrow_mut()`), **panicking with `BorrowError`**. In `dna-calc-desktop`, `App::form_message` (`app.rs:482-486`) reaches `form_input_came()` through `self.with_shown_host(...)`, which takes a *shared* `self.skin.try_borrow()`. That shared borrow succeeds even while `App::tick_server` (`app.rs:797`) holds a shared `self.skin.borrow()` and `SkinHost::advance` holds `self.state.borrow_mut()`. Any re-entrant `@form` WebView message during a nested pump (e.g., COM STA dispatch, or after `wait_pump` prematurely clears `HOLDING = false` at `app.rs:303`) aborts the process across WebView2's COM callback boundary.
  2. **`App::tick_server` holds `self.skin.borrow()` across every `self.post_to(...)` COM call (`app.rs:797-800`):**
     ```rust
     for (channel, control, bytes) in self.skin.borrow().tick(elapsed, Duration::from_millis(6)) {
         self.post_to(channel, &control, bytes.as_deref());
     }
     ```
     Because `self.skin.borrow()` is a temporary in the `for` header, Rust keeps the `Ref<'_, SkinCarrier>` borrow alive throughout the loop body across every `self.post_to` → `WebView::post` → `PostWebMessageAsString` COM call. Any synchronous re-entry into `request_to_server` or `finish_pending_close` triggers `BorrowMutError` across FFI.
  3. **Modal close prompt pumps without `HOLDING` / `ASKING` (`closing.rs:112-129`):** `keeps_or_drops` calls `dialogs::message(...)` without setting `HOLDING`/`ASKING`, allowing WebView messages and ticks to mutate the closing workbook or re-enter `closing.rs` while the Save/Don't Save/Cancel dialog is open.
- **Code Reference:**
  - `DnaCalc/crates/calc-skin-host/src/lib.rs:944-959` (`SkinHost::form_input_came`), `waiting_macro.rs:671-678` (`resume_form`).
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:482-492` (`form_message`), `:796-800` (`tick_server`).
  - `DnaCalc/apps/dna-calc-desktop/src/app/closing.rs:50-53,108-130` (`finish_pending_close`, `keeps_or_drops`).
- **Minimal Fix:**
  1. In `SkinHost::form_input_came`, replace `self.state.borrow()` / `self.state.borrow_mut()` with `try_borrow()` / `try_borrow_mut()`, returning `Ok(false)` when busy.
  2. In `app.rs:797`, collect packets (`let packets = self.skin.try_borrow().map(|s| s.tick(...)).unwrap_or_default();`) so the `Ref` drops *before* iterating and calling `self.post_to(...)`.
  3. Wrap `dialogs::message` in `closing.rs` with RAII `HOLDING`/`ASKING` guards (and use `try_borrow_mut()` in `closing.rs:51`).

---

### [MEDIUM] `calc-com-host` `ICTPFactory::CreateCTP` Performs Zero ActiveX Filtering and Propagates Positive Win32 Errors as `SUCCEEDED` HRESULTs (`DnaCalc/crates/calc-com-host/src/office/panes.rs:80-102`, `DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:82-122`)

- **Failure Mechanism:**
  Cross-verifying `p2-07` Cross-Crate Assumption #1 confirms both halves fail across the `calc-com-host` ↔ `dna-calc-desktop` ↔ `calc-platform-desktop` boundary:
  1. `Office::create_pane` (`crates/calc-com-host/src/office/panes.rs:80-102`) passes the add-in's `control` string straight to `panes.create(...)` (`apps/dna-calc-desktop/src/app/native_panes.rs:91` → `task_pane.rs:84-94`), which resolves arbitrary ProgIDs/CLSIDs via `CLSIDFromString` / `CLSIDFromProgID` + `CoCreateInstance(..., CLSCTX_INPROC_SERVER)` with no control allowlist or denylist (e.g., `Shell.Explorer.2`).
  2. When `TaskPane::new` fails at `task_pane.rs:121`, it returns `Err(unsafe { GetLastError() } as i32)` — a **positive** Win32 error code (e.g., `5` or `1400`) — and `panes.rs:96` propagates it verbatim as `Err(AutoError::Status(code))` without checking `code < 0`. COM callers checking `SUCCEEDED(hr)` (`hr >= 0`) treat the failure as success with an uninitialized/null pane output pointer.
- **Code Reference:**
  - `DnaCalc/crates/calc-com-host/src/office/panes.rs:80-102` (`Office::create_pane`).
  - `DnaCalc/apps/dna-calc-desktop/src/app/native_panes.rs:91-97` (`NativePanes::create`).
  - `DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:82-122` (`TaskPane::new`).
- **Minimal Fix:**
  Convert `GetLastError()` via `HRESULT_FROM_WIN32` in `task_pane.rs:121`, defensively clamp `if code >= 0 { E_FAIL.0 } else { code }` in `panes.rs:96`, and enforce any ActiveX ProgID/CLSID policy in `Office::create_pane` before delegating to `TaskPanes::create`.

---

### [MEDIUM] `browser_worker.js` Uncaptured JS Intrinsics Allow Guest Prototype Pollution of Host Bridge Framing (`DnaCalc/crates/calc-js-host/src/browser_worker.js:23-29,75-76,152,157,177-205,281,300`)

- **Failure Mechanism:**
  While `apps/dna-calc-preview-worker/src/bin/dna-calc-preview-worker-web.rs:134` and `deploy/caddy/headers.caddy:31-32` properly configure `BrowserWorker::serve_from` and emit `Content-Security-Policy: default-src 'none'; script-src 'unsafe-eval' blob:`, `crates/calc-js-host/src/browser_worker.js` only captures `Promise.prototype.then` (as `whenSettled`) and `Map` (as `Requests`), leaving `Map.prototype.{get,set,delete}`, `ArrayBuffer`, `DataView`, `Uint8Array`, `Uint16Array`, `TextDecoder`, `Object.keys`, `Array.prototype.indexOf`, and `Promise.prototype.then` (at lines `281` and `300`) uncaptured. After guest code executes via `globalEval(m.source)` (`:284`), a hostile custom function script can redefine `Map.prototype.delete` or `DataView`/`Uint8Array` to intercept/spoof async or streaming `tell([request, bytes])` replies across request IDs or corrupt `apart()` serialization.
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/browser_worker.js:23-31`, `:75-76` (`apart`), `:152,157` (`readText`, `readArguments`), `:177-205` (`waiting` `Map`), `:281,300` (`.then(...)`).
- **Minimal Fix:**
  Capture and bind `Map.prototype.{get,set,delete}`, `ArrayBuffer`, `DataView`, `Uint8Array`, `Uint16Array`, `TextDecoder`, `Object.keys`, and `Array.prototype.indexOf` at IIFE startup, and use `whenSettled(...)` at lines `281` and `300` instead of calling `.then(...)` on the potentially polluted prototype.

---

### [MEDIUM] Confirmed Desktop WebView Extra-Channel `WireSession` Leak Due to `socketCarrier`-Only `bye` Gate (`DnaCalc/apps/dna-calc-preview/web/desktop-bridge.js:172-182`, `DnaCalc/apps/dna-calc-desktop/src/app.rs:607-610`, `DnaCalc/apps/dna-calc-desktop/src/carrier.rs:178-187,221-225`)

- **Failure Mechanism:**
  Cross-checking `desktop-bridge.js` against `dna-calc-desktop/src/app.rs` and `carrier.rs` confirms a concrete cross-boundary resource leak (`p2-08` Cross-Crate Assumption #7): `dna-calc-desktop/src/app.rs:607-609` already implements `if message == "bye" { self.skin.borrow_mut().close_extra(channel); return; }`, **but** `DesktopWorker.prototype.terminate()` (`desktop-bridge.js:172-182`) sends `this._prefix + "bye"` **only** inside `if (socketCarrier)`. Under native desktop WebViews (`WebView2` / `wry`, where `socketCarrier == false`), terminating any secondary `DesktopWorker` (`channel > 0`) deletes the JS listener locally without notifying the Rust host, leaking its `WireSession` and `HostSession` in `SkinCarrier.extras` (which also has no channel-count cap in `open_extra`/`handle_message`) for the lifetime of the primary workbook.
- **Code Reference:**
  - `DnaCalc/apps/dna-calc-preview/web/desktop-bridge.js:172-182` (`DesktopWorker.prototype.terminate`).
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:600-616` (`request_to_server`).
  - `DnaCalc/apps/dna-calc-desktop/src/carrier.rs:178-187,221-225` (`open_extra`, `close_extra`, `handle_message`).
- **Minimal Fix:**
  In `desktop-bridge.js:175`, post `this._prefix + "bye"` whenever `this._channel !== 0` on both desktop WebView and socket carriers (guarding with `socket.readyState` only when `socketCarrier` is true), and enforce a maximum channel count (e.g., 32) in `SkinCarrier::open_extra` and `handle_message`.

---

## Pass 2 Cross-Crate Assumption Verification Table

| Source & ID | Cross-Crate Assumption | Verdict | Direct Verification Evidence |
|---|---|---|---|
| `p2-06` #2 | `apps/dnacalc/src/session.rs:379` `install_application_in` loader/saver/grant policy enforcement | **PARTIALLY SOUND** | `apps/dnacalc/src/session.rs:373-386` gates `loader` and `saver` with `load.needs_unguarded() && cli.level != Unguarded` (returning `FILES_AT_GUARDED`), unlike `dna-calc-desktop/src/engine.rs:231` and `calc-hosting-ffi/src/com.rs:144`. However, `grant` still passes `ProjectGrant::trust_all` for the CLI `--macro-level` without checking MOTW on child workbooks opened via `Workbooks.Open`. |
| `p2-06` #7 | `calc-js-host` `BrowserWorker::serve_from(url)` + strict `default-src 'none'` CSP configured by web host | **VERIFIED SOUND** (with **MEDIUM** Finding #8) | `apps/dna-calc-preview/web/worker.js:4` sets `self.__dnaAddinWorker`, `apps/dna-calc-preview-worker/src/bin/dna-calc-preview-worker-web.rs:129-136` enforces `crossOriginIsolated` and calls `BrowserWorker::serve_from(script)`, and `deploy/caddy/headers.caddy:31-32` (tested by `tools/xtask-harness/src/site.rs:1924-1927`) emits `Content-Security-Policy: default-src 'none'; script-src 'unsafe-eval' blob:`. Desktop/`dnacalc serve` use native `QuickJs`. However, `browser_worker.js` leaves several JS intrinsics uncaptured (Finding #8). |
| `p2-06` #8 | `calc-js-host` `Boa` gated strictly to `MacroSecurity::Unguarded` across all callers | **VERIFIED SOUND** | Workspace-wide search confirms `Boa::new` is constructed in production **only** at `crates/calc-addin-host/src/js.rs:59` (`load_js_addin_on`), strictly after `backend.admit(policy)?` (`:54`) which refuses `Boa` under `Off` and `Guarded` (`:19-27`). |
| `p2-06` #9 | `calc-office-js::manifest::load` raw URL strings validated by all callers before WebView/script load | **VERIFIED SOUND for URLs; VIOLATED for symlinks** (Finding #4) | `crates/calc-skin-host/src/office_addins.rs:394-406` (`resource`) resolves manifest URLs exclusively to in-memory `.zip` keys; `apps/dnacalc/src/office_addins.rs:162-182` (`asset`) and `apps/dnacalc/src/office_page.rs:57-73` reject `:`, `\`, `?`, `#`, `..` and enforce `canonicalize(...).starts_with(root)`. No caller navigates a WebView to `javascript:`/`file:`/`data:` or remote manifest URLs. However, `apps/dna-calc-desktop/src/office.rs:53` (`gather`) follows symlinks via `DirEntry::metadata()` (Finding #4). |
| `p2-07` #1 | `calc-com-host` `TaskPanes::create` filters ActiveX ProgIDs/CLSIDs and checks `hr < 0` | **VIOLATED** (Finding #7) | `crates/calc-com-host/src/office/panes.rs:80-102` performs zero ProgID/CLSID filtering and propagates `Err(code)` verbatim as `AutoError::Status(code)`, turning `task_pane.rs:121`'s positive `GetLastError() as i32` into a `SUCCEEDED` HRESULT. |
| `p2-07` #2 | `FormulaPolicy::default()` (`Unguarded`) vs `follow_shown_workbook` attaching `ThreadedFetch`/`LocalFiles` | **PARTIALLY VIOLATED** (Finding #5) | `shown_workbook.rs:232` → `take_in_opened_by_macro` (`macros.rs:214`) *does* call `set_formula_policy` before `follow_shown_workbook` (`app.rs:444-445`) runs. However, `Workbooks.Add(Template:=...)` leaves `file_location == None` → `FileOrigin::Local` → `FormulaPolicy::unguarded()`, `Factory::create` runs `Workbook_Open` under `FormulaPolicy::unguarded()` before `make_workbook` clamps it (`books.rs:1328`), and `make_workbook` copies per-workbook `grants` while `take_in_opened_by_macro` can raise policy back to the global default. |
| `p2-07` #3 | `loopback::answer_post` ↔ `calc-skin-host::agent_message(..., last=true)` termination & proposal-only boundaries | **VERIFIED SOUND** | `crates/calc-skin-host/src/agent.rs:163-168`, `agent/protocol.rs:107-114`, and `agent/tools.rs:459-484` return `AgentReply::Later` **only** when `news.is_empty() && !last && seconds > 0` (`tools.rs:471`); `last == true` always terminates with `Outcome::Said`. `agent_port` connects with `Origin::Agent` + `WritePolicy::Propose` (`agent.rs:194`); all 6 tools are read-only or stage proposals via `Operation::Propose` without direct cell mutation. (Note: `serve/agent.rs` can still hang during modal UserForms — Finding #2.) |
| `p2-07` #5 | `calc-host-vba::macro_files::MacroFilePlan::directories()` containment under `dnacalc --sandbox` Landlock | **VIOLATED** (Finding #1) | `macro_files.rs:414` mounts full `$HOME` (`ReadWrite`) under `--sandbox --macro-level unguarded`; `:186-193` allows `/` on non-`C:` drives; `:131-156` reads ambient `~/.config/dnacalc/mounts.toml`; `:429-487` mounts entire parent directories of workbooks and `--dialog-answers` files; and `sandbox.rs:170` grants `EXECUTE` on writable mounts (`W+X`). |
| `p2-07` #6 | `calc-surrogate-wire` rejects oversized frames pre-allocation, unsolicited callbacks, and wrong incarnations | **VERIFIED SOUND** (minor uncapped sets) | `crates/calc-surrogate-wire/src/lib.rs:339-345` rejects `length > self.limit` before payload allocation; `:437-441` refuses mismatched incarnations; `:685-688` rejects unsolicited `Callback` frames when `!self.open.contains_key(&parent)`. (Minor: `callbacks` and `refused` `BTreeSet`s have no cap per open request, and `Outbound::frame:398` clamps `> u32::MAX` instead of returning an error.) |
| `p2-07` #7 | `desktop-bridge.js` & `office-frame.html` rely on host WebView origin/navigation enforcement | **CONFIRMED AMPLIFIED** | `desktop-bridge.js:121-134,276-294` unconditionally trusts every `host` message (including `hostDesktop.look` CSS text). Because Windows WebView2 omits `WebMessageReceived` origin checks and `NavigationStarting` (`p2-07` Critical #1) and Unix `wry` allows `blob:` / `None == None` (`p2-07` Medium #10), any navigated untrusted document gains full bridge access. |
| `p2-08` #1 | `calc-doc`/`calc-host` color producers (`resolve_color`, `shape_colour::css`, `ChartView`) → SVG/HTML `inner_html` sinks | **VERIFIED SOUND** | Verified `calc-doc/src/look.rs:562-615`, `calc-doc/src/load/theme.rs:76-82`, `calc-host/src/shape_colour.rs:126-133`, `calc-host/src/chart.rs:498-573,735-775`, `calc-skin-host/src/slicers.rs:35-45`, `calc-skin-host/src/drawn.rs:60-84`, and `calc-chart-render/src/svg.rs:263-279,979-997,2551,2920,3522`. Every color is validated to 6 ASCII hex digits or formatted from integer channels (`#RRGGBB`/`rgba(...)`), `dashes()` uses a closed literal allowlist, and `font-family` is XML-escaped. |
| `p2-08` #3 | `calc-skin-host` `SkinHost.state` single-threaded re-entrancy (`waiting_macro.rs:602,618,633`, `office_panes.rs:226,306`) | **VIOLATED IN `form_input_came` & `dna-calc-desktop`** (Finding #6) | Inside `calc-skin-host`, `Connection::enter()` (`lib.rs:2395-2403`) blocks packet re-entry and all `surfaces::run()` / `handler(input)` sites release `RefMut<State>` first. However, `SkinHost::form_input_came` (`lib.rs:944-959`) falls through a busy `resume_form` into panicking `self.state.borrow()`, `App::tick_server` (`app.rs:797-800`) holds `self.skin.borrow()` across every `self.post_to(...)` COM call, and `closing.rs:112-129` pumps modal dialogs without `HOLDING`/`ASKING`. |
| `p2-08` #5 | `calc-skin-host` `pivot_rule.rs` & `chart_design.rs` static arrays vs `calc-host` enum variants | **VERIFIED IN PARITY TODAY** | Verified 14/14 `PivotTest` (`calc-doc-model/src/pivot.rs:287-302`), 3/3 `PivotTop` (`:267-274`), 32/32 `PivotFilterKind::Period` (`period_days` + `period_months` vs `column_filter.rs:149-160`, with `load/pivot.rs:1433-1438` rejecting unknown XML period strings), and 9/9 `SeriesKind` (`calc-skin/src/workbook.rs:2568-2578`). No runtime panic today; exhaustive `match` remains recommended to prevent future drift. |
| `p2-08` #6 | `batch.rs` (`EnterSelection`, `FormatCells`, `ClearContents`) bounded for full-sheet selections (`A1:XFD1048576`) | **VERIFIED SOUND** | `EnterSelection`/`EnterLiteral` enforce `COPY_LIMIT` (`crates/calc-host/src/session.rs:3338`); `ClearContents` emits O(1) `CellEdit::Clear { area }` (`batch.rs:1473`); `FormatCells` (`crates/calc-host/src/format.rs:1529-1599`) operates over sparse `StyleRun`s and stored `cell_formats()` records (and `with_rounded_constants` at `:1387` iterates only populated cells via `model().cells(*area)`), never enumerating 17B cells. |
| `p2-08` #7 | `desktop-bridge.js:172-182` missing `bye` on desktop WebView ↔ `dna-calc-desktop/src/carrier.rs` | **VIOLATED** (Finding #9) | `dna-calc-desktop/src/app.rs:607-609` handles `bye` via `close_extra(channel)`, but `desktop-bridge.js:175` only sends `bye` when `socketCarrier` is true, leaking every terminated secondary `DesktopWorker` in `SkinCarrier.extras`. |
| `p2-16` #2 | `DnaCalc/Cargo.lock` & Cargo feature graph never activate `serde_json/arbitrary_precision` | **VERIFIED CLEAN TODAY** | Verified directly via `cargo metadata --format-version 1` and `cargo metadata --all-features --format-version 1`: both resolve `serde_json@1.0.154` strictly to `["alloc", "default", "std"]` (zero `arbitrary_precision` across `DnaCalc`, `CalcVBA`, and `CalcForms`). Feature-resilient `NodeVisitor::visit_map` remains recommended defense-in-depth. |
| `p2-16` #3 | `dnacalc serve` owner-thread concurrency, `Policy::owner`/`forms` mutexes, `PageLetters::tell`, `serve/agent.rs`, modal forms | **VIOLATED** (Findings #2, #3) | No mutex lock-order cycle exists (`Policy::owner`/`forms` cloned and dropped before channel sends; `PAGE_LETTERS` recovers from poison). However, `PageLetters::tell` / `LetterWidths::read` is vulnerable to a 60-byte CPU hang / multi-GiB OOM DoS (Finding #3), `Policy::forms` is globally unscoped across tabs (hijack/misrouting), and `SocketLink::wait()` blocks `dnacalc-runtime` indefinitely during modal UserForms, starving other tabs and hanging `serve/agent.rs` HTTP threads forever (Finding #2). |
