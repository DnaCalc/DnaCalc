# Pass 2 Deep Correctness & Systems Audit — Slice P2-06 (Host, Object Model, Macro Security, VBA Bridge, VBA Debug & JS/Office.js Hosts)

**Scope:**
- `DnaCalc/crates/calc-host/src/` (`runtime/call_stack.rs`, `runtime/caller.rs`, `runtime/exec.rs`, `automation.rs`, `automation/books.rs`, `automation/mutation.rs`, `automation/chart_export.rs`, `automation/print_files.rs`, `automation/pictures.rs`, `session.rs`, `state.rs`, `actions.rs`, `tables.rs`, `copy_metadata.rs`, `lib.rs`)
- `DnaCalc/crates/calc-object-model/src/` (`policy.rs`, `command_bars.rs`, `addin_calls.rs`, `profile/worksheet_function.rs`, `descriptor/reach.json`)
- `DnaCalc/crates/calc-macro-security/src/lib.rs`
- `DnaCalc/crates/calc-host-vba/src/` (`trust.rs`, `book.rs`, `lib.rs`, `command.rs`, `macro_files.rs`, `addin.rs`)
- `DnaCalc/crates/calc-vba/src/` (all 7 `unsafe` sites, all 13 TLS slots, `virtual_fs.rs`, `calcforms.rs`, `projection.rs`, `runtime/spreadsheet.rs`, `events/source.rs`, `events.rs`, `dialog.rs`, `office.rs`, `policy.rs`, `lib.rs`)
- `DnaCalc/crates/calc-vba-debug/src/lib.rs` (and its direct delegation into `CalcVBA/crates/calcvba-debug-agent` & `calcvba-debug-wire`)
- `DnaCalc/crates/calc-js-host/src/` (`v8_engine.rs`, `quickjs.rs`, `boa_backend.rs`, `browser_engine.rs`, `browser_guest.rs`, `browser_worker.js`, `office_api.rs`)
- `DnaCalc/crates/calc-office-js/src/` (`exec.rs`, `manifest.rs`, `wire.rs`, `wire/messages.rs`, `events.rs`)

**Summary Counts:** **5 CRITICAL**, **7 HIGH**, **6 MEDIUM**, **2 LOW** (20 findings total).

---

## Findings

### [CRITICAL] `MacroSecurity::Guarded` Completely Bypassed on the Excel Object Model for All Non-`.xlam` Workbooks (`.xlsm`/`.xlsb`/`.xltm`) (`DnaCalc/crates/calc-host-vba/src/lib.rs:1249-1260`)

- **Failure Mechanism:**
  When `calc-host-vba` prepares a workbook's VBA project under a `ProjectGrant` (including `VbaPolicy::Guarded`), it constructs `WorkbookAutomation` via `WorkbookAutomation::with_caller(...)` **only** when `host.loaded().spreadsheet_format() == SpreadsheetFormat::Xlam`. Every other macro-bearing format (`.xlsm`, `.xlsb`, `.xltm`, `.xls`) takes the `else` branch and constructs `WorkbookAutomation::with_runtime(...)` (`DnaCalc/crates/calc-host-vba/src/lib.rs:1259`), which calls `WorkbookAutomation::with_policy(host, PolicyChecker::default())` (`DnaCalc/crates/calc-host/src/automation.rs:418-422`).
  `PolicyChecker::default()` (`DnaCalc/crates/calc-object-model/src/policy.rs:238-240`) hardcodes `level: || MacroSecurity::Unguarded`. Consequently, `WorkbookAutomation::invoke` (`DnaCalc/crates/calc-host/src/automation.rs:2160`, `self.policy.check(call)?;`) **never denies any object-model member in `reach.json`** for Guarded `.xlsm`/`.xlsb` workbooks — permitting `Workbooks.Open`, `Workbooks.OpenText`, `Workbook.SaveAs`, `Workbook.SaveCopyAs`, `Workbook.Close(SaveChanges:=True)`, `Application.ExecuteExcel4Macro`, `Application.RegisterXLL`, `Application.SendKeys`, `Workbook.FollowHyperlink`, and `Application.Run`. Combined with `Factory::read` (Finding #2) and native host loaders/savers (`dna-calc-desktop`, `dnacalc.dll`), a Guarded `.xlsm` macro achieves arbitrary host filesystem read/write and violates DNA Calc's core `MacroSecurity::Guarded` guarantee (`DnaCalc/crates/calc-macro-security/src/lib.rs:78-80`).
  Additionally, even when `with_caller` *is* invoked (for `.xlam`), `calc-host-vba/src/lib.rs:1256` hardcodes `ModelOrigin::Local` instead of the file's actual `FileOrigin`, and `WorkbookAutomation::with_caller` (`automation.rs:434`) installs a no-op audit sink (`|_| {}`), dropping all `PolicyAudit` records. Finally, `WorkbookAutomation::set_context` (`automation.rs:447-452`) mutates `self.level`, which is silently ignored by `PolicyChecker::default()` on scopes created via `new`/`with_runtime`.
- **Code Reference:**
  - `DnaCalc/crates/calc-host-vba/src/lib.rs:1249-1260`:
    ```rust
    let automation = if let Some(grant) = &grant
        && host.loaded().spreadsheet_format() == calc_host::SpreadsheetFormat::Xlam
    { ... WorkbookAutomation::with_caller(...) }
    else { WorkbookAutomation::with_runtime(application.clone(), &placement.runtime) };
    ```
  - `DnaCalc/crates/calc-host/src/automation.rs:418-422` (`with_runtime`), `427-452` (`with_caller`, `set_context`), `644-646` (default `MacroSecurity::Unguarded`), `2160` (`self.policy.check(call)?;`).
  - `DnaCalc/crates/calc-object-model/src/policy.rs:238-240` (`PolicyChecker::default`).
- **Minimal Fix:**
  Remove the `SpreadsheetFormat::Xlam` condition in `DnaCalc/crates/calc-host-vba/src/lib.rs:1249-1260` so **every** granted project constructs `WorkbookAutomation::with_caller(...)` using the grant's `MacroSecurity` level and true `FileOrigin` (and forwards `PolicyAudit` into `calc_vba::events::record_object_denial` / the load audit log). In `DnaCalc/crates/calc-host/src/automation.rs`, wire `new()` and `with_runtime()` to read `self.level` via `PolicyChecker::new` so `set_context()` always updates enforced policy.

---

### [CRITICAL] Guarded Sandbox Escape via Missing `reach.json` File I/O Declarations & `Factory::read` Policy-Refusal Fallback (`DnaCalc/crates/calc-host-vba/src/book.rs:335-343`)

- **Failure Mechanism:**
  Two defects combine to allow even a properly `Guarded` `.xlam` or `.xlsm` macro to read arbitrary files from the host OS filesystem:
  1. `Workbooks.Add (Method)` (which accepts `Template:=<file_path>` and reads that file via `Factory::add_from`, `DnaCalc/crates/calc-host/src/automation/books.rs:1256-1258`) is **completely absent** from `DnaCalc/crates/calc-object-model/descriptor/reach.json` (unlike `Workbooks.Open` and `Workbooks.OpenText`). `_Chart.Export (Method)`, `*ExportAsFixedFormat (Method)`, `Shapes.AddPicture`, `Pictures.Insert`, and `AddIns.Add` are also absent from `reach.json` despite performing host file reads/writes (`chart_export.rs:68`, `print_files.rs:148`, `pictures.rs:110`, `addin_list.rs:165-169`). Thus `PolicyChecker::check` (`policy.rs:297-299`) immediately returns `Ok(())` in `Guarded` mode.
  2. When `Workbooks.Add(Template:="/etc/passwd")` (or any `.xlsx`/`.xlsm`/`.csv`/`.txt` path) executes, `Factory::add_from` (`book.rs:394`) calls `Factory::read` (`book.rs:335-343`):
     ```rust
     match (read(path), &self.options.loader) {
         (Some(Ok(bytes)), _) => Ok(bytes),
         (Some(Err(why)), Some(loader)) => loader(path).map_err(|_| why),
         (Some(Err(why)), None) => Err(why),
         (None, Some(loader)) => loader(path).map_err(|_| not_found(path)),
         ...
     }
     ```
     When `VbaAutomationHost::read` (`calc-host-vba/src/lib.rs:168-174`) denies the read with `Some(Err(AutoError::excel(1004, "... FILES_AT_GUARDED")))` (or returns `None` when no virtual/mounted files are attached), `Factory::read` **unconditionally falls back to `self.options.loader(path)`**. In `apps/dna-calc-desktop/src/engine.rs:231-238` and `crates/calc-hosting-ffi/src/com.rs:144`, `options.loader` directly calls `std::fs::read(path)` without checking `MacroSecurity`, loading the host file into a new workbook whose cells the Guarded macro can immediately exfiltrate.
- **Code Reference:**
  - `DnaCalc/crates/calc-host-vba/src/book.rs:335-343` (`Factory::read`), `393-420` (`Factory::add_from`).
  - `DnaCalc/crates/calc-host/src/automation/books.rs:1247-1277` (`books_add`).
  - `DnaCalc/crates/calc-object-model/descriptor/reach.json:1-57` (missing `Workbooks.Add`, `_Chart.Export`, `ExportAsFixedFormat`, `Shapes.AddPicture`, `Pictures.Insert`, `AddIns.Add`).
  - `DnaCalc/apps/dna-calc-desktop/src/engine.rs:231-238` and `DnaCalc/crates/calc-hosting-ffi/src/com.rs:144` (ungated `std::fs::read` loaders).
- **Minimal Fix:**
  1. In `Factory::read` (`book.rs:335-343`), never fall back to `self.options.loader` when `read(path)` returns a policy denial (`AutoError::PolicyDenied` or `FILES_AT_GUARDED`), and pass caller `MacroSecurity` to `BookFactory::open`/`open_text`/`add_from` so `options.loader` is never invoked for `Guarded`/`Off` callers.
  2. In `books_add` (`calc-host/src/automation/books.rs:1256`), enforce `Capability::FsRead` / `Capability::Network` via `self.policy` whenever `Template` is `AutoValue::Text(_)`, and add `_Chart.Export`, `*ExportAsFixedFormat`, `Shapes.AddPicture`, `Pictures.Insert`, and `AddIns.Add` to `reach.json` (with `fs.write` / `fs.read` as appropriate).

---

### [CRITICAL] Use-After-Free of `Box<HeapWatch>` on `V8::load_module` Error Path (`DnaCalc/crates/calc-js-host/src/v8_engine.rs:233-236, 300-301`)

- **Failure Mechanism:**
  In `V8::load_module`, local variables are declared in order:
  1. `let mut isolate = v8::Isolate::new(params);` (`line 233`)
  2. `let stop = Arc::new(Stop::default());` (`line 234`)
  3. `let watch = Box::new(HeapWatch { ... });` (`line 235`)
  4. `isolate.add_near_heap_limit_callback(near_heap_limit, &*watch as *const HeapWatch as *mut c_void);` (`line 236`)
  On line 300 (`let (context, helpers) = outcome?;`), if script compilation, module instantiation, or execution fails (syntax error, exception, timeout, or heap exhaustion during load), Rust returns early and drops locals in **reverse declaration order**: `watch` is dropped and freed **first**, while `isolate` is still alive and holds the raw pointer `&*watch` in its near-heap-limit callback list! When `isolate` subsequently drops and runs teardown/GC, any invocation of `near_heap_limit` dereferences the freed `Box<HeapWatch>` (`v8_engine.rs:102`, Use-After-Free).
  Furthermore, `near_heap_limit` (`lines 101-107`) is an `unsafe extern "C" fn` without `catch_unwind`, does not check `data.is_null()`, and performs unchecked `current + 8 * 1024 * 1024` (overflow panic across `extern "C"` = UB).
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/v8_engine.rs:101-107` (`near_heap_limit`), `233-236`, `300-301` (`V8::load_module`).
- **Minimal Fix:**
  Declare `let watch` (or wrap `(isolate, watch)` in a RAII guard whose `Drop` drops `isolate` before `watch`, or call `isolate.remove_near_heap_limit_callback(near_heap_limit, 0)` before dropping `watch`) so `watch` always outlives `isolate` on both `Ok` and `Err`/unwind paths. In `near_heap_limit`, check `data.is_null()` and use `current.saturating_add(8 * 1024 * 1024)` (and wrap body in `std::panic::catch_unwind`).

---

### [CRITICAL] `extern "C"` Unwind UB & Concurrent Atomic Wrap-Around in V8 `Budget` Allocator (`DnaCalc/crates/calc-js-host/src/v8_engine.rs:51-76`)

- **Failure Mechanism:**
  1. `budget_free` (`v8_engine.rs:69-76`) is an `unsafe extern "C" fn` invoked directly by V8 C++ code with **no `catch_unwind`**, and calls `Layout::from_size_align(len.max(1), 16).expect("layout of an allocated block")` (`line 74`). Any invalid/mismatched `len` triggers a Rust panic across the `extern "C"` FFI boundary (immediate UB / process abort).
  2. `reserve()` (`lines 51-68`) accounts for `ArrayBuffer` memory with:
     ```rust
     let before = budget.used.fetch_add(len, Ordering::SeqCst);
     if before.saturating_add(len) > budget.limit {
         budget.used.fetch_sub(len, Ordering::SeqCst);
         return std::ptr::null_mut();
     }
     ```
     Because `v8::new_default_platform(0, false)` (`line 33`) runs concurrent V8 background threads sharing the `ArrayBuffer::Allocator`, an allocation request with a huge `len` (e.g., wrapping `before + len` modulo `usize::MAX + 1`) transiently wraps `budget.used` to a value *smaller* than `before` prior to `fetch_sub(len)`. A concurrent thread allocating during that window observes the wrapped lower `used` and bypasses `budget.limit`.
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/v8_engine.rs:51-76` (`reserve`, `budget_allocate`, `budget_allocate_uninitialized`, `budget_free`, `budget_drop`).
- **Minimal Fix:**
  Replace the `fetch_add`/rollback sequence in `reserve()` with a lock-free `budget.used.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |used| used.checked_add(len).filter(|&next| next <= budget.limit))` so `used` never exceeds `budget.limit` or wraps. In `budget_free`, replace `.expect(...)` with `let Ok(layout) = Layout::from_size_align(len.max(1), 16) else { return; };` and wrap all 4 `extern "C"` callbacks in `std::panic::catch_unwind` (or keep them strictly panic-free).

---

### [CRITICAL] Multi-User Temp-Dir Symlink / Pre-Creation Hijack & Non-CSPRNG Auth Token in DAP Rendezvous (`DnaCalc/crates/calc-vba-debug/src/lib.rs:91-103`)

- **Failure Mechanism:**
  `DebugHost::listen` (`calc-vba-debug/src/lib.rs:79-104`) delegates directly to `calcvba_debug_agent::SessionDebugger::listen` -> `AttachPoint::bind` -> `Rendezvous::write` (`CalcVBA/crates/calcvba-debug-wire/src/lib.rs:664-687`).
  1. `rendezvous_path(pid)` places `<pid>.json` (containing the loopback port and auth token) inside `std::env::temp_dir().join("calcvba-debug")`, which on Linux/Unix is the shared world-writable `/tmp/calcvba-debug/`.
  2. `Rendezvous::write` calls `std::fs::create_dir_all(folder)` (inheriting default umask, without checking directory owner `uid == geteuid()` or setting `0o700`) and then opens `&path` with `OpenOptions::new().write(true).create(true).truncate(true).mode(0o600)`.
  3. On Unix, `OpenOptions::mode(0o600)` **only applies when creating a new file** and `open()` **follows symlinks** (`O_NOFOLLOW` is not set; `create_new(true)` is not used). A local attacker on a multi-user host can pre-create `/tmp/calcvba-debug/` (`0777`) and pre-create `<pid>.json` (`0666`, attacker-owned) or a symlink:
     - With a pre-created `0666` file, DNA Calc writes the auth token into the attacker-readable file; the attacker reads the token, connects to `127.0.0.1:<port>`, and gains **arbitrary VBA execution and live code injection (`on_edit`)** inside DNA Calc's process.
     - With a symlink, DNA Calc truncates and overwrites arbitrary victim-owned files.
  4. In addition, `new_token()` (`CalcVBA/crates/calcvba-debug-wire/src/lib.rs:697-712`) generates the 128-bit session token from `std::collections::hash_map::RandomState::new()` (SipHash-1-3, explicitly non-cryptographic) + `SystemTime::now()` instead of an OS CSPRNG.
- **Code Reference:**
  - `DnaCalc/crates/calc-vba-debug/src/lib.rs:91-103` (`DebugHost::listen`).
  - `CalcVBA/crates/calcvba-debug-agent/src/attach.rs:37-48` (`AttachPoint::bind`).
  - `CalcVBA/crates/calcvba-debug-wire/src/lib.rs:664-712` (`rendezvous_path`, `Rendezvous::write`, `new_token`).
- **Minimal Fix:**
  On Unix, place the rendezvous directory under `$XDG_RUNTIME_DIR/calcvba-debug` (or a per-UID directory `calcvba-debug-<uid>` verified to be owned by `geteuid()`, non-symlink, mode `0o700`), unlink any pre-existing path, and create `<pid>.json` via `create_new(true)` + `O_NOFOLLOW` + `mode(0o600)` (or atomic temp-file + `rename` inside the `0o700` user-owned directory). Generate the 128-bit token using OS CSPRNG (`getrandom` / `BCryptGenRandom`).

---

### [HIGH] MOTW & `ProjectGrant` Bypass on Workbooks Opened by VBA (`Workbooks.Open` / `Workbooks.Add(Template:=...)`) (`DnaCalc/crates/calc-host-vba/src/book.rs:281-293, 411, 437`)

- **Failure Mechanism:**
  `Factory::open` (`book.rs:437`) and `Factory::add_from` (`book.rs:411`) forward `self.options.grant.as_ref()` verbatim into `Factory::create` -> `prepare_file_project_with_events` (`book.rs:281-293`) without checking the opened file's `FileOrigin` (Mark of the Web `ZoneId=3/4` or UNC `Network` path). Whenever an embedding sets `ApplicationOptions::grant = Some(...)` (as `DnaCalc/crates/calc-hosting-ffi/src/com.rs:146` does), opening an internet-downloaded or network `.xlsm`/`.xltm` workbook via `Workbooks.Open` or `Workbooks.Add(Template:=...)` silently compiles and executes its `Workbook_Open` macros, bypassing `calc-macro-security`'s `FileOrigin::block()` gate (`calc-macro-security/src/lib.rs:427-434`).
- **Code Reference:**
  - `DnaCalc/crates/calc-host-vba/src/book.rs:262-293` (`Factory::create`), `411` (`add_from`), `437` (`open`).
  - `DnaCalc/crates/calc-hosting-ffi/src/com.rs:138-149` (`grant: Some(ProjectGrant::trust_all("dnacalc.dll", policy))`).
- **Minimal Fix:**
  Replace the static `grant: Option<ProjectGrant>` field in `ApplicationOptions` with a per-file grant resolver callback `grant_for: Option<Rc<dyn Fn(&str, &[u8]) -> Option<ProjectGrant>>>` that evaluates `FileOrigin` / MOTW and `MacroPolicy` for each newly opened path before granting macro execution (defaulting to `None` when origin cannot be verified).

---

### [HIGH] Guaranteed Out-of-Bounds Slice Panics, `wasm32` `usize` Overflow & 2 GiB OOM DoS in `VirtualFileSystem` (`DnaCalc/crates/calc-vba/src/virtual_fs.rs:1466-1470, 1551-1581`)

- **Failure Mechanism:**
  `VirtualFileSystem` (used by browser/portable VBA file I/O) has three concrete bounds/resource bugs triggered directly by ordinary VBA statements:
  1. **Guaranteed panic in `get_record_variant` (`lines 1554-1559` and `1571-1576`):**
     After seeking past EOF (e.g., `Open "a.bin" For Binary As #1 : Seek #1, 100`), `start = 99` while `entry.data.len() == 0`.
     - For `VarType::String` (`lines 1558-1559`): `end = (start + want).min(entry.data.len())` evaluates to `0`, and `&entry.data[99..0]` **panics** (`slice index starts at 99 but ends at 0`).
     - For any fixed-size scalar (`lines 1575-1576`): `avail = entry.data.len().saturating_sub(start).min(size)` evaluates to `0`, and `&entry.data[99..99]` **panics** (`range start index 99 out of range for slice of length 0`).
  2. **Unchecked `usize` overflow on `wasm32` (primary target):**
     `start + want` (`lines 1555, 1558`), `start + 2 + len` (`line 1551`), `start + size` (`line 1571`), `pos + bytes.len()` (`lines 1099, 1171`), and `start + bytes.len()` (`line 1467`) use unchecked addition. On 32-bit `wasm32`, `Seek #1, 2147483647` (`0x7FFF_FFFF`) with `str_len = i32::MIN` (`unsigned_abs() = 0x8000_0000`) overflows `usize` (panics in debug, wraps to `0` in release). Additionally `entry.position = end as i32` (`lines 1108, 1180, 1476, 1565, 1580`) silently wraps negative past `i32::MAX`.
  3. **Single-statement 2 GiB OOM DoS:**
     `Put #1, 2147483647, CByte(1)` (`line 1469`) or `Seek #1, 2147483647 : Print #1, "x"` (`line 1101`, `1173`) immediately calls `entry.data.resize(2_147_483_647, 0)` with **no per-file or total virtual-FS byte budget**, immediately exhausting host RAM / crashing wasm32 linear memory.
- **Code Reference:**
  - `DnaCalc/crates/calc-vba/src/virtual_fs.rs:1099-1110` (`print_line_variant`), `1171-1182` (`write_bytes_variant`), `1466-1479` (`put_record_variant`), `1544-1582` (`get_record_variant`).
- **Minimal Fix:**
  Clamp `let clamped_start = start.min(entry.data.len());` before slicing in `get_record_variant`, use `checked_add` / `saturating_add` on all offset arithmetic (returning VBA error 6 Overflow on `> i32::MAX`), and enforce a configurable per-file and total virtual-FS byte cap (e.g., 64 MiB default, returning VBA error 61 "Disk full" before `entry.data.resize`).

---

### [HIGH] Destructive Data Loss on Failed Rename in `VirtualFileSystem::name_variant` (`DnaCalc/crates/calc-vba/src/virtual_fs.rs:1909-1930`)

- **Failure Mechanism:**
  `name_variant` (`Name old_path As new_path`) removes the source `Node` from `old_parent` (`line 1915`) **before** verifying that `new_parent` exists (`line 1926`) or that `new_path` is not a subdirectory inside `old_path`. If `new_parent` is missing (e.g., `Name "C:\Users\Browser\Documents\data.txt" As "C:\MissingDir\data.txt"`) or is a child of `old_path` (e.g., `Name "C:\a" As "C:\a\sub\a"`), line 1927 returns `Err(76)` ("destination path not found") while dropping `node`, **permanently deleting the source file or entire directory tree**.
- **Code Reference:**
  - `DnaCalc/crates/calc-vba/src/virtual_fs.rs:1909-1930` (`VirtualHostServices::name_variant`).
- **Minimal Fix:**
  Before removing `old_name`, verify that (a) `new_parent` exists and is a directory (`mount.root.get(new_parent).is_some_and(Node::is_dir)`), and (b) when `old_res.mount_index == new_res.mount_index`, `new_res.rel_segments` does not start with `old_res.rel_segments` (case-insensitively). Only remove from `old_parent` once insertion into `new_parent` is guaranteed to succeed.

---

### [HIGH] Unbounded V8 Heap-Ceiling Ratcheting via `near_heap_limit` (`DnaCalc/crates/calc-js-host/src/v8_engine.rs:101-107, 336-339`)

- **Failure Mechanism:**
  Each time a V8 guest exhausts its old-space ceiling, `near_heap_limit` (`v8_engine.rs:106`) returns `current + 8 * 1024 * 1024` so V8 has headroom to unwind the terminated call. However, V8 treats the returned value as the isolate's **new old-space limit**. On the very next `V8::invoke_sync` (`lines 336-338`), the host resets `stop.heap_exhausted = false`, calls `isolate.cancel_terminate_execution()`, and continues executing on the **same isolate** with its permanently raised heap ceiling. A malicious JS custom function that retains arrays on `globalThis` and triggers `near_heap_limit` on each cell recalculation ratchets V8's heap limit upward by +8 MiB per invocation indefinitely, defeating `ExecLimits::heap_bytes`.
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/v8_engine.rs:101-107` (`near_heap_limit`), `334-361` (`V8::invoke_sync`).
- **Minimal Fix:**
  Either destroy and recreate the V8 isolate (`self.realm = None`, or reload from source as `BrowserWorker` does after timeout) whenever `stop.heap_exhausted` triggers, or call `isolate.automatically_restore_initial_heap_limit(...)` / refuse further calls on an isolate that hit `heap_exhausted`.

---

### [HIGH] Per-Invocation OS Thread Spawn DoS & Panic on Thread Exhaustion in V8 `Watchdog` (`DnaCalc/crates/calc-js-host/src/v8_engine.rs:116-145, 339`)

- **Failure Mechanism:**
  `V8::invoke_sync` (`line 339`) arms a fresh `Watchdog` on **every** custom-function cell evaluation, calling `std::thread::spawn` (`line 119`) and blocking in `thread.join()` on drop (`line 142`).
  1. Recalculating a workbook with thousands of cells invoking a V8 custom function spawns and joins thousands of OS threads serially, causing severe latency amplification and CPU/kernel DoS.
  2. `std::thread::spawn` **panics** if the OS refuses thread creation (`EAGAIN` / `ENOMEM` / `RLIMIT_NPROC`), crashing the host process instead of returning a `JsHostError`.
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/v8_engine.rs:116-145` (`Watchdog::arm`, `Watchdog::drop`), `252` (`load_module`), `339` (`invoke_sync`).
- **Minimal Fix:**
  Keep a single reusable watchdog thread per `Realm` (or a shared timer thread across isolates) driven by a `Mutex<(Option<Instant>, bool)>` + `Condvar`, created once via `std::thread::Builder::new().spawn(...)` returning `Result<_, JsHostError>` instead of panicking.

---

### [HIGH] `QuickJs` `LATER` Prototype Pollution (Request-ID Spoofing), Persistent Runaway Timers & Missing Stack Limit (`DnaCalc/crates/calc-js-host/src/quickjs.rs:30-97, 179-223, 374-386`)

- **Failure Mechanism:**
  1. **Prototype pollution & result spoofing:** `LATER` (`quickjs.rs:30-97`) captures `Date.now`, `Function.prototype.call`, and `Promise.prototype.then`, but leaves `Map.prototype`, `Array.prototype.push`/`splice`/`findIndex`, `Promise.resolve`, `Math.max`, and `Number` uncaptured. A malicious guest script can override `Array.prototype.splice` or `Map.prototype[Symbol.iterator]` so that `later.take()` (`quickjs.rs:203-216`) returns forged `[request_id, true, value]` tuples, settling arbitrary open cell requests with attacker-chosen values or breaking `QuickJs::turn()`.
  2. **Persistent runaway `setInterval` DoS:** When `self.turn()` times out (`take_settled`, `lines 374-386`), it reports errors for `self.open`, **but never clears `LATER`'s `timers` map and keeps `self.streams` entries in `self.open`**. Every subsequent `take_settled()` call re-fires the runaway `setInterval` callback, stalling the host thread for a full `ExecLimits::time` wall deadline on every tick.
  3. **No explicit QuickJS C-stack limit:** `QuickJs::load_module` (`lines 245-261`) calls `runtime.set_memory_limit(...)` but never calls `runtime.set_max_stack_size(...)`, leaving native stack consumption to rquickjs/QuickJS defaults (risky on threads with smaller stacks or deep host-reentrant frames).
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/quickjs.rs:30-97` (`LATER`), `179-223` (`turn`), `245-261` (`load_module`), `374-386` (`take_settled`).
- **Minimal Fix:**
  In `LATER`, capture and bind all intrinsic methods (`Map.prototype.get`/`set`/`delete`/`entries`, `Array.prototype.push`/`splice`, `Promise.resolve`, `Math.max`, `Number`) at init time before guest code runs, and validate `request` in `QuickJs::turn` against `self.open.contains_key(&request)`. On timeout in `take_settled`, clear `LATER`'s `timers`, `waiting`, and `settled` structures and clear `self.open` / `self.streams` (or tear down the realm). Call `runtime.set_max_stack_size(512 * 1024)` in `load_module`.

---

### [HIGH] Unbounded Memory & O(N²) Handle-Allocation DoS + `i32` Overflow in `calc-office-js` (`DnaCalc/crates/calc-office-js/src/exec.rs:18-20, 77, 140-162, 342, 443-460`)

- **Failure Mechanism:**
  `Executor` and `OfficeEventBuffer` accept untrusted JSON batches from Office.js add-in webviews with no resource ceilings:
  1. **Unbounded state growth:** `Executor::handles` (`exec.rs:18`, client-chosen `(context, handle)` keys, with `Op::Track` preventing release on `final_release`), `Executor::seen` (`exec.rs:20, 77`, retains every `batch_id` forever), `OfficeEventBuffer::subscriptions` (`events.rs:19, 39-47`), and `OfficeEventBuffer::pending` (`events.rs:18, 153`) have no upper limits. A malicious add-in can exhaust host memory and pin unbounded `RangeLeases` in `calc-host`.
  2. **O(N²) CPU DoS in `Executor::to_wire` (`exec.rs:443-460`):**
     ```rust
     let mut next = (1 << 53) - 1;
     to_wire(value, &mut |object| {
         while handles.contains_key(&(context, next)) {
             next -= 1;
         }
         handles.insert((context, next), ...);
         next
     })
     ```
     Every call restarts `next` at `(1 << 53) - 1` and linearly scans downward. An untrusted add-in sending `K` `Op::Root` ops with `out = (1 << 53) - 1 .. (1 << 53) - K` causes every subsequent `Load`/`items` object allocation to probe `K` keys (O(N²) per batch).
  3. **Unchecked `i32` offset arithmetic (`exec.rs:342`):** `AutoValue::I4(n + o)` panics in debug / wraps in release if `n == i32::MIN` and `o < 0` (or `i32::MAX` and `o > 0`).
- **Code Reference:**
  - `DnaCalc/crates/calc-office-js/src/exec.rs:18-21`, `77`, `140-162`, `341-345`, `443-460`.
  - `DnaCalc/crates/calc-office-js/src/events.rs:18-19`, `39-53`, `153`.
- **Minimal Fix:**
  Enforce explicit caps on `handles.len()`, `ops.len()`, `subscriptions.len()`, and `pending.len()` (returning `GeneralException` when exceeded); replace unbounded `seen: HashSet<u64>` with a bounded sliding window or monotonic `batch_id` requirement; maintain a monotonic per-context server-handle cursor (or split client vs. server handle ranges by sign/high bit) so `to_wire` is O(1); and use `n.checked_add(o)` in `exec.rs:342`.

---

### [MEDIUM] Unvalidated URL Schemes & Unbounded DOM Complexity in `calc-office-js` Manifest Loader (`DnaCalc/crates/calc-office-js/src/manifest.rs:101-224, 284-497`)

- **Failure Mechanism:**
  1. Neither `load_json` (`manifest.rs:101-224`) nor `load_xml` (`manifest.rs:332-497`) validates URL schemes on `task_pane_url`, `function_file_url`, `custom_functions[i].script_url`, `custom_functions[i].metadata_url`, `commands[i].on_ribbon.icon`, or `ShowTaskpane { url }`. Untrusted manifests specifying `javascript:...`, `file:///...`, `data:...`, or unencrypted `http://...` URLs are accepted verbatim. (Note: while the 7 `.unwrap()` calls in `parse_xml` at lines `298, 306, 307, 311, 315, 325, 329` were verified to uphold the sentinel-stack invariant and cannot panic, the parser's security boundary lacks URL and size enforcement.)
  2. `parse_xml` (`lines 284-330`) bounds nesting depth at 63 and rejects `DocType`, but imposes no total input size, element count, or attribute count limit. Subsequent DOM queries in `load_xml` (`lines 443-494`) perform repeated recursive `.all(...)` traversals inside nested loops, enabling quadratic CPU/memory amplification on large untrusted XML manifests.
- **Code Reference:**
  - `DnaCalc/crates/calc-office-js/src/manifest.rs:133-216` (`load_json`), `284-330` (`parse_xml`), `353-495` (`load_xml`).
- **Minimal Fix:**
  Enforce a manifest byte limit (e.g., 1 MiB) and total XML node/attribute budget in `parse_xml` / `load_json`, and validate every extracted URL to allow only safe schemes (`https://`, loopback `http://localhost`/`127.0.0.1` where explicitly permitted, or safe relative zip paths without `..` or scheme prefixes), rejecting `javascript:`, `data:`, `file:`, and `vbscript:`.

---

### [MEDIUM] `DNACFS01` Binary Store Unbounded Recursion Stack Overflow & Silent `u32` Truncation (`DnaCalc/crates/calc-vba/src/virtual_fs.rs:2291-2378`)

- **Failure Mechanism:**
  1. `decode_tree` (`virtual_fs.rs:2330-2378`) parses a `DNACFS01` serialized virtual-FS store with **no maximum path depth, entry count, or total decoded size limit**. A ~20 KB crafted store containing a single path with 10,000 `"a/a/.../a"` segments constructs a 10,000-level nested `Node` tree via `root.ensure_dir_path(parent, mtime)` (`line 2358`), causing a **stack overflow** during recursive `encode_tree::walk` (`line 2293`), recursive `Node::get_mut`, or recursive `Drop` — especially fatal under `wasm32`'s small default call stack.
  2. `encode_tree` (`lines 2316, 2322, 2324`) casts `entries.len() as u32`, `path_bytes.len() as u32`, and `data.len() as u32` without checked conversion, silently truncating lengths > 4 GiB and emitting a corrupt store.
- **Code Reference:**
  - `DnaCalc/crates/calc-vba/src/virtual_fs.rs:2291-2328` (`encode_tree`), `2330-2378` (`decode_tree`).
- **Minimal Fix:**
  Enforce a maximum directory depth (e.g., 64 segments), maximum entry count, and maximum total decoded bytes in `decode_tree` (returning `Err(...)`), use `u32::try_from` in `encode_tree`, and reject trailing unparsed bytes or non-zero `ensure_dir_path` failures instead of `let _ =`.

---

### [MEDIUM] Symlink Escape Out of Mounted / Confined Directories in `macro_files::host_file` (`DnaCalc/crates/calc-host-vba/src/macro_files.rs:308-328`)

- **Failure Mechanism:**
  `host_file` translates a Windows-persona path to a host filesystem path under mounted directories by splitting on `/` and `\`, rejecting `".."` components (`line 310`), matching the longest mount prefix (`line 316`), and joining remaining segments case-insensitively (`lines 317-326`). It **never canonicalizes the resolved host path or checks `canonical.starts_with(mount_root)`**. If a symlink exists inside a mounted folder (including under `--sandbox` / `confined: true`), `host_file` returns a path that traverses the symlink outside the mounted root, bypassing directory confinement.
- **Code Reference:**
  - `DnaCalc/crates/calc-host-vba/src/macro_files.rs:308-328` (`host_file`).
- **Minimal Fix:**
  Canonicalize the resolved path (or its existing parent via `canonical_host_path`) before returning and verify `canonical.starts_with(host)`; return `None` if resolution escapes `host`.

---

### [MEDIUM] Unchecked `SharedArrayBuffer` Length Overflow, Unbounded Inbox & Depth Leak in `BrowserWorker` / `BrowserGuest` (`DnaCalc/crates/calc-js-host/src/browser_engine.rs:180-186, 243-244`)

- **Failure Mechanism:**
  1. `Live::reply_after` (`browser_engine.rs:243-244`) reads `length` from shared memory (`Atomics::load(&self.flags, 1)? as u32`) and computes `HEADER + length` without `checked_add` or checking `length <= BUFFER_BYTES - HEADER`. A corrupted or hostile sub-Worker writing `-1` (`0xFFFF_FFFFu32`) to `flags[1]` overflows `u32` (panics in debug, wraps to `15` in release).
  2. `Live::listen` (`browser_engine.rs:180-186`) pushes every incoming `MessageEvent` into `Inbox` (`Rc<RefCell<Vec<(u64, Vec<u8>)>>>`) with no message-count or total-byte cap, enabling memory exhaustion in the parent WASM worker if a guest spams settled/streaming replies.
  3. `BrowserGuest::converse` (`browser_guest.rs:112-114`) increments `self.depth` before `serve(question)` and decrements manually afterwards without a `Drop` guard; if `serve` unwinds and is caught, `self.depth` permanently leaks toward `MAX_DEPTH`. Also `end += Date::now() - asked` (`line 124`) allows unbounded host-callback turns without a total turn cap.
- **Code Reference:**
  - `DnaCalc/crates/calc-js-host/src/browser_engine.rs:177-189` (`Live::listen`), `227-245` (`Live::reply_after`).
  - `DnaCalc/crates/calc-js-host/src/browser_guest.rs:94-126` (`BrowserGuest::converse`).
- **Minimal Fix:**
  Validate `length <= BUFFER_BYTES - HEADER` (using `HEADER.checked_add(length)`) in `reply_after`; enforce an inbox byte/entry cap in `Live::listen`; guard `self.depth` in `BrowserGuest::converse` with a RAII `Drop` guard and add a maximum host-callback turn count per request.

---

### [MEDIUM] Missing Panic-Safe `Drop` Guards on Thread-Local State Across `calc-vba`, `calc-host`, and `calc-object-model` (`DnaCalc/crates/calc-vba/src/events/source.rs:1214-1226, 1493-1525`)

- **Failure Mechanism:**
  Three thread-local state transitions mutate TLS before invoking arbitrary closures/VBA/host callbacks and restore the previous value manually afterwards without a `Drop` guard:
  1. `calc-vba/src/events/source.rs:1214-1226` (`run_procedure_recorded`) and `1493-1525` (`PausedRun::slice`): if a panic unwinds through VBA execution and is caught at a COM/FFI/XLL `catch_unwind` boundary, `RUN_DEPTH` remains permanently `> 0` and `OBJECT_DENIALS`/`MISSING` remain swapped. Thereafter `take_missing()` (`line 78`) permanently returns empty and subsequent runs never clear `OBJECT_DENIALS` (`line 1215`).
  2. `calc-host/src/automation/books.rs:858-863` (`with_opener_events`): a panic inside `open()` leaves `OPENING` pinned to the failed runtime's `Weak<HostRuntime>`.
  3. `calc-object-model/src/profile/worksheet_function.rs:49-54` (`call_as_application`): a panic before `take_application_call()` leaves `AS_APPLICATION = true`, silently turning the next `WorksheetFunction.<name>` 1004 runtime error on that thread into a returned worksheet error value.
- **Code Reference:**
  - `DnaCalc/crates/calc-vba/src/events/source.rs:77-79, 1214-1226, 1493-1525`.
  - `DnaCalc/crates/calc-host/src/automation/books.rs:858-863`.
  - `DnaCalc/crates/calc-object-model/src/profile/worksheet_function.rs:49-54`.
- **Minimal Fix:**
  Wrap each TLS mutation in a small stack-allocated RAII `Drop` guard that unconditionally restores the saved value (`depth`, `OBJECT_DENIALS`/`MISSING`, `OPENING`, and previous `AS_APPLICATION`) on both normal return and unwind.

---

### [MEDIUM] Unbounded `Box::leak` String Interning in `calc-host-vba` (`DnaCalc/crates/calc-host-vba/src/command.rs:793-808`)

- **Failure Mechanism:**
  `interned(text: String) -> &'static str` stores leaked heap allocations (`Box::leak(text.into_boxed_str())`) into a thread-local `OWNERS: RefCell<BTreeSet<&'static str>>` with no size limit or eviction (`command.rs:797-807`), called from `application_run` (`line 1015`) when converting `NotModelled` refusal owners. If dynamic or untrusted strings ever flow through this path, heap memory leaks permanently for the process lifetime.
- **Code Reference:**
  - `DnaCalc/crates/calc-host-vba/src/command.rs:793-808`, `1015`.
- **Minimal Fix:**
  Cap `OWNERS.len()` (e.g., 256 entries, falling back to a static owner literal like `"dc-vba"` once full) or change `AutoError::NotModelled::owner` to `Cow<'static, str>`.

---

### [LOW] `Executor::release` and `Executor::bind` Hold `handles.borrow_mut()` Across `ObjectModel::released` (`DnaCalc/crates/calc-office-js/src/exec.rs:113-121, 142-153`)

- **Failure Mechanism:**
  Both `Executor::release` (`exec.rs:114-120`) and `Executor::bind` (`exec.rs:142-153`) call `self.model.released(object)` while holding a mutable `RefCell` borrow (`self.handles.borrow_mut()`). Although `WorkbookAutomation::released` does not re-enter `Executor`, `Executor<M: ObjectModel>` is generic over any `ObjectModel`; any implementation whose `released` hook re-enters `Executor` will panic with `BorrowMutError`.
- **Code Reference:**
  - `DnaCalc/crates/calc-office-js/src/exec.rs:113-121` (`release`), `140-162` (`bind`).
- **Minimal Fix:**
  Collect the removed `ObjectRef`s into a local `Vec` (or extract the conflicting `Option<ObjectRef>`), drop the `RefMut` guard on `self.handles`, and then call `self.model.released(...)`.

---

### [LOW] Audit Verification Notes: `CallStack` Soundness, `calcforms.rs` TLS Counters & `tables.rs` / `copy_metadata.rs` / `actions.rs` Panic Audit

- **Failure Mechanism / Verification Result:**
  - **`CallStack` (`DnaCalc/crates/calc-host/src/runtime/call_stack.rs:28-55`):** Verified **sound** against Pass 1's `Running::drop` double-borrow concern — both `lend()` and `with_loan()` drop their `Ref`/`RefMut` borrows of `self.frames` before invoking `call()` / `use_loan()`, `EventLoan` uses `try_borrow`/`try_borrow_mut` returning `Err(busy())`, and `&WorkbookAutomation` / `&dyn EventSession` remain alive on the native stack until `Running::drop` truncates the frame. Minor hardening: `Running::drop` should still use `if let Ok(mut frames) = self.stack.frames.try_borrow_mut()` for defense-in-depth, and `calcforms.rs:436` (`NEXT_WINDOW.with(|next| next.replace(next.get() + 1))`) uses unchecked `i32` addition (wraps/panics in debug after `i32::MAX` windows).
  - **`tables.rs`, `copy_metadata.rs`, `actions.rs`:** All three prepare pure `Vec<CellEdit>` batches without mutating `HostState` in place (so `?` returns leave zero partial mutations). `tables.rs::validate()` (`line 2630`) enforces `row_count > header_rows + totals_rows`, preventing underflow/overflow in `TableChange::Options`, and `copy_metadata.rs:169-185` clips partial final fill tiles before calling `CellKey::new(...).unwrap()`.
  - **`calc-vba` 7 `unsafe` sites:** Verified `projection.rs:244` and `calcforms.rs:373` keep `Rc` alive in both payload and services for canonical `identity`; verified `runtime/spreadsheet.rs:495` (`invoke_double_slot`) is bounds- and signature-checked in `CalcVBA/crates/calcvba-host-api/src/object.rs:531-541`; `runtime/spreadsheet.rs:835-868` forwards `unsafe fn bind_native_dispatch_*` unchanged (see Cross-Crate Assumptions below).
  - **`Boa` (`calc-js-host/src/boa_backend.rs`):** Intentional documented trade-off (`CONTRACT.md:17-21`): Boa lacks heap/wall limits and is gated to `Unguarded`-only by `calc-addin-host`.
- **Code Reference:**
  - `DnaCalc/crates/calc-host/src/runtime/call_stack.rs:28-55`.
  - `DnaCalc/crates/calc-vba/src/calcforms.rs:50-64, 436`.
  - `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:495-503, 835-868`.
- **Minimal Fix:**
  Use `wrapping_add(1)` / `checked_add` for `NEXT_WINDOW` in `calcforms.rs:436` and `try_borrow_mut()` in `Running::drop` (`call_stack.rs:30`).

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calc-host-vba` → `calc-host` (`WorkbookAutomation::with_caller` & `PolicyChecker`):**
   - `calc-host` assumes callers that run untrusted/Guarded code construct `WorkbookAutomation` via `with_caller` (not `new`/`with_runtime`) and pass the true `FileOrigin` + an audit sink. **Currently violated** by `calc-host-vba/src/lib.rs:1249-1260` (which skips `with_caller` for all non-`.xlam` workbooks and passes `ModelOrigin::Local` for `.xlam`).
2. **`calc-host-vba` (`ApplicationOptions::loader`/`saver`/`grant`) → `calc-hosting-ffi` (`com.rs`), `dna-calc-desktop`, `calc-skin-host`, `dnacalc`:**
   - `calc-host-vba/src/book.rs:240-246` documents `"The loader checks the level itself"` and relies on callers to supply `grant` only for trusted/origin-verified files. **Currently violated** by `apps/dna-calc-desktop/src/engine.rs:231-238` and `crates/calc-hosting-ffi/src/com.rs:144-146` (which pass ungated `std::fs::read`/`std::fs::write` and a blanket `ProjectGrant::trust_all`). Pass 3 should also audit `apps/dnacalc/src/session.rs:379` (timed out during read) and all other `install_application*` callers.
3. **`calc-vba` (`runtime/spreadsheet.rs:835-868`) → `CalcVBA` (`calcvba-com` / `ComHal::bind_native_dispatch_*`):**
   - `SpreadsheetHost::bind_native_dispatch_object_variant` (`line 846`) and `bind_native_dispatch_value` (`line 866`) return `Err(OutsideRule::NoNativeObject.refuse())` without releasing `dispatch: *mut c_void` when `self.com` is `None`. Pass 3 must verify whether `ComHal::bind_native_dispatch_*` callers in `CalcVBA` / `calc-com-host` transfer an owning COM refcount (in which case returning `Err` leaks a COM refcount) or borrow `dispatch` and `AddRef` internally.
4. **`calc-vba` (`projection.rs:244`, `calcforms.rs:373`) → `CalcVBA` (`calcvba_host_api::HostObject::new_with_services`):**
   - `calc-vba` passes `identity = Rc::as_ptr(&inner).cast()` and assumes `HostObject` never dereferences `identity` as a COM vtable pointer and never outlives its retained `payload`/`services` `Rc`s (including during `resolve_interface` views and JIT/VM3 dispatch).
5. **`calc-vba` (`office.rs:200, 207`) → `CalcVBA` (`calcvba_office::Project::read_bin_with_limits` / `read_bin_for_execution`):**
   - `calc-vba` relies entirely on `calcvba_office::ReadLimits::default()` to bound untrusted `vbaProject.bin` CFB decompression bombs, stream sizes, and module counts (except mini-FAT chain validation in `office.rs:227-314`). Pass 3 must verify `calcvba-office` honors `ReadLimits` before allocating on untrusted OVBA RLE streams.
6. **`calc-vba-debug` (`lib.rs:91`) → `CalcVBA` (`calcvba-debug-agent` & `calcvba-debug-wire`):**
   - `calc-vba-debug` assumes `SessionDebugger::listen` safely creates a user-private rendezvous file and cryptographically unguessable token. **Confirmed violated** in `CalcVBA/crates/calcvba-debug-wire/src/lib.rs:664-712` (Finding #5).
7. **`calc-js-host` (`browser_engine.rs` & `browser_worker.js`) → Browser Host / Web Server CSP:**
   - `BrowserWorker` (`CONTRACT.md:26-34`) assumes the hosting web page calls `BrowserWorker::serve_from(url)` with a strict CSP (`default-src 'none'; script-src 'unsafe-eval' blob:`) to block dynamic `import("https://...")` from inside the sub-Worker. Pass 3 must verify desktop/web apps actually configure `serve_from` and emit that CSP header.
8. **`calc-js-host` (`boa_backend.rs`) → `calc-addin-host` (`js.rs`):**
   - `Boa` assumes callers enforce `MacroSecurity::Unguarded` before constructing/running `Boa` (`CONTRACT.md:17-21`), because `Boa` enforces neither `ExecLimits::time` nor `ExecLimits::heap_bytes`. Pass 3 must verify no caller bypasses `JsBackend::admit`.
9. **`calc-office-js` (`manifest.rs`) → `calc-skin-host` / `dnacalc` / desktop WebView hosts:**
   - `calc-office-js::manifest::load` returns raw unvalidated URL strings (`task_pane_url`, `function_file_url`, `script_url`, `metadata_url`, `icon`). Pass 3 must verify every caller validates URL schemes/origins before navigating a WebView or fetching remote scripts.
10. **`calc-host` (`automation.rs` / `runtime/exec.rs`) & `calc-vba` (13 TLS slots) → Single-Thread STA / Re-entrancy Discipline:**
    - `CallStack`, `HostRuntime`, `WorkbookAutomation`, `SESSION_MODELS`, `EVENT_HUBS`, `calcforms.rs` (8 TLS cells), and `OfficeEventBuffer` all rely on single-threaded execution on the owning thread and non-reentrant `RefCell` borrows during `ObjectModel::released` / `EventHub::callbacks` / `calcforms::WINDOWS` mutations. Pass 3 must verify cross-crate callback chains (COM → `calc-host` → VBA → `CalcForms` / `UserFunction` → XLL → COM) cannot trigger `RefCell` `BorrowMutError` or cross-thread TLS mismatches.
