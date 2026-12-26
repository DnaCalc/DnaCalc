# Pass 3 Concurrency, Async & Cross-Boundary Audit — Seam 3B (Host, COM, XLL, Add-in, Surrogate & FFI Boundary)

**Seam Audited:**
`calc-host` ↔ `calc-object-model` ↔ `calc-com-host` ↔ `calc-xll-host`/`abi`/`shim` ↔ `calc-addin-host` ↔ `calc-surrogate-wire` ↔ `calc-ffi-*`/`calc-hosting-ffi` ↔ desktop hosts (`dna-calc-desktop`, `dna-onecalc-desktop`, `dnacalc`, `calc-platform-desktop`, `calc-skin-host`) ↔ `CalcVBA` (`calcvba-com`, `calcvba-host-api`, `calcvba-office`).

**Summary Counts (New / Cross-Boundary Findings):**
- **CRITICAL:** 3
- **HIGH:** 4
- **MEDIUM:** 2
- **LOW:** 0
- **Total:** 9

---

## Findings

### [CRITICAL] Unconstrained Surrogate-to-Controller Privilege Escalation via `Service` Callbacks (Arbitrary File Read/Write, Macro-Security Downgrade & Path-Traversal Process Launch) (`DnaCalc/apps/dna-onecalc-desktop/src/surrogate.rs:175-224, 689-711`; `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:274-368`)

- **Failure Mechanism:**
  The add-in surrogate architecture isolates untrusted native XLL/COM/VBA add-in execution in a separate child process (`dna-onecalc-desktop --surrogate`) so the controller owns UI dialogs, settings, and user-authorized file access. That trust boundary is completely defeated by the `Service` callback dispatcher:
  1. During **any** outer `Remote::exchange` call (including ordinary `Request::Evaluate`, `Request::Addins`, or `Request::LoadAddin`), `Remote::exchange` (`apps/dna-onecalc-desktop/src/surrogate.rs:689-711`) accepts any `Incoming::Callback` carrying any `Service` enum variant and dispatches it unconditionally to `serve(files, service)` (`surrogate.rs:175-224`) with **zero check** that the active outer `Request` authorizes that `Service`.
  2. Four `Dialogs` (`impl Files`) handlers in `apps/dna-onecalc-desktop/src/app.rs:274-368` perform unchecked privileged host actions on surrogate-supplied arguments:
     - **`Service::ReadRecent { path }` (`app.rs:274-280`):** Calls `calc_platform_desktop::origin::open_file(path)` on **any** path supplied by the surrogate without checking `self.settings.borrow().recent.contains(...)` — allowing arbitrary host file read.
     - **`Service::WriteInPlace { path, bytes }` (`app.rs:302-309`):** Calls `std::fs::write(path, bytes)` on **any** path supplied by the surrogate without verifying `self.path.as_deref() == Some(Path::new(path))` — allowing arbitrary host file overwrite.
     - **`Service::StoreMacroLevel { level }` (`app.rs:286-290`):** Persists any `MacroSecurity` level (including `MacroSecurity::Unguarded`) straight to `&self.macro_folder` on disk, even if the controller was started with `--macros off` or while handling an unrelated `Evaluate` request.
     - **`Service::OpenInDnaCalc { path: None, name, bytes }` (`app.rs:351-367`):** Computes `let copy = folder.join(name); std::fs::write(&copy, bytes)?;` with **no path-traversal or absolute-path check** on `name` (in Rust, `Path::join` with an absolute path like `C:\Users\...\evil.dll` or `..\..\...` escapes `folder`), and then spawns `dna-calc-desktop.exe --open <file>`.
- **Code Reference:**
  - `DnaCalc/apps/dna-onecalc-desktop/src/surrogate.rs:175-224` (`serve`), `689-711` (`Remote::exchange`).
  - `DnaCalc/apps/dna-onecalc-desktop/src/app.rs:274-280` (`Dialogs::read_recent`), `286-290` (`Dialogs::store_macro_level`), `302-309` (`Dialogs::write_in_place`), `334-368` (`Dialogs::open_in_dna_calc`).
- **Minimal Fix:**
  1. Restrict which `Service` variants `Remote::exchange` permits per outer `Request` kind (e.g., `Request::Evaluate` permits no `Service` file/settings/process callbacks; `StoreMacroLevel` is only allowed when handling a macro-level change request and never when `MacroPolicy` is pinned).
  2. In `Dialogs::read_recent`, verify `path` matches an entry in `self.settings.borrow().recent`; in `Dialogs::write_in_place`, verify `self.path.as_deref() == Some(Path::new(path))`; in `Dialogs::open_in_dna_calc`, sanitize `name` to a single normal filename component (`Path::new(name).file_name()`) with no path separators or `..` (and reject if `path` is not `self.path`).

---

### [CRITICAL] `dna-onecalc-desktop` Completely Bypasses `MacroSecurity::Off` / `Guarded` & MOTW When Loading `.xlam`, `.xll`, and VBA Modules (`DnaCalc/apps/dna-onecalc-desktop/src/host.rs:515-569, 1009-1038`; `DnaCalc/apps/dna-onecalc-desktop/src/addins.rs:73-84, 101, 112-116`; `DnaCalc/crates/calc-addin-host/src/host.rs:410-468, 548-550`)

- **Failure Mechanism:**
  Pass 2-05 Assumption #8 noted that `AddinHost::load_vba_addin` (`calc-addin-host/src/host.rs:410-468`) takes no `MacroSecurity` policy or `ProjectGrant` and immediately compiles and executes `Workbook_Open` and `Workbook_AddinInstall` at load time, relying on callers to gate it. Auditing its sole production caller (`dna-onecalc-desktop`) confirms that **no gating exists at all**:
  1. `Host::load_addin_with_lifecycle` (`apps/dna-onecalc-desktop/src/host.rs:515-569`, invoked by `Request::LoadAddin`, `Request::LoadAddinNative`, and `ProviderOperation::LoadNative`) checks only extension (`.xll`/`.xlam`), duplicate path, and optional `expected_hash`. It **never checks `self.port.session().macro_policy()`** or the file's `FileOrigin` (Mark of the Web / network zone).
  2. For `.xlam`, line 552 calls `self.libs.load_xlam(&path, &project, install)` → `AddinHost::load_vba_addin_part` → `AddinHost::load_vba_addin` (`calc-addin-host/src/host.rs:423-453`), which passes **`&Default::default()` (`calc_vba::LoadContext::default()` = `PolicyMode::Full`, completely unguarded)** and immediately runs `workbook.open(...)` (`Workbook_Open`) and `workbook.addin_install(...)` (`Workbook_AddinInstall`) — even when `dna-onecalc-desktop` was started with **`--macros off`** or **`--macros guarded`** (`apps/dna-onecalc-desktop/src/app.rs:940-945, 1063-1068`).
  3. Similarly, `.xll` loading (`host.rs:558`) executes `xlAutoOpen` native code without checking `MacroSecurity::Unguarded`, `Request::LoadVba` (`host.rs:1021-1025`) calls `AddinHost::load_vba_module` under `&Default::default()` (`PolicyMode::Full`) without checking `macro_policy()`, and `Addins::callables` (`apps/dna-onecalc-desktop/src/addins.rs:113`) calls `AddinHost::callables()` (`calc-addin-host/src/host.rs:548-550`), which hardcodes `MacroSecurity::Unguarded` instead of `callables_for_policy(level)`.
- **Code Reference:**
  - `DnaCalc/apps/dna-onecalc-desktop/src/host.rs:445-455, 515-569, 1009-1038` (`Host::load_addin_with_lifecycle`, `Request::LoadAddin`, `Request::LoadVba`).
  - `DnaCalc/apps/dna-onecalc-desktop/src/addins.rs:59-84, 98-116` (`Addins::load_xll`, `load_xlam`, `load_vba`, `callables`).
  - `DnaCalc/crates/calc-addin-host/src/host.rs:359-388, 410-468, 548-556` (`AddinHost::load_vba_module`, `load_vba_addin`, `callables`).
- **Minimal Fix:**
  1. Require `MacroSecurity` / `calc_vba::LoadContext` (constructed from the active `MacroPolicy` and verified `FileOrigin` / MOTW) as an explicit parameter to `AddinHost::load_vba_addin`, `load_vba_addin_part`, and `load_vba_module`, refusing when `MacroSecurity::Off` and enforcing `PolicyMode::Safe` under `MacroSecurity::Guarded`.
  2. In `apps/dna-onecalc-desktop/src/host.rs:515-569` and `1021-1025`, check `self.port.session().macro_policy()` (refusing `.xll` unless `Unguarded`, refusing `.xlam`/VBA when `Off` or blocked by MOTW/network origin under `Guarded`, and forwarding the active `MacroSecurity` level to `AddinHost::callables_for_policy(level)`).

---

### [CRITICAL] Windows STA Teardown Leak Past `CoUninitialize()` in `dna-calc-desktop` (`--app` & `--engine`) via `HostRuntime::thread_default()` → `HostSession` → `AutomationObserver` → Strong `Rc<Projection>` (`DnaCalc/apps/dna-calc-desktop/src/app.rs:928, 1129-1130`; `DnaCalc/apps/dna-calc-desktop/src/app/com.rs:57`; `DnaCalc/apps/dna-calc-desktop/src/app/classic_com.rs:39`; `DnaCalc/apps/dna-calc-desktop/src/main.rs:232-242, 305`; `DnaCalc/crates/calc-host/src/automation.rs:757-762`; `DnaCalc/crates/calc-host/src/automation/books.rs:134-137`)

- **Failure Mechanism:**
  Pass 2-04 Assumption #5 requires `Projection` to drop **before** `Shell::drop` calls `DestroyWindow(self.root)` and `CoUninitialize()` (`platform/calc-platform-desktop/src/shell.rs:453-468`). Tracing strong `Rc` ownership across `dna-calc-desktop` proves this invariant is **violated on every Windows shutdown** in both `--app` (normal and headless `-Embedding`) and `--engine` modes:
  1. `HostRuntime::thread_default()` (`calc-host/src/automation/books.rs:134-137, 241-243`) returns a clone of `DEFAULT_RUNTIME`, a `ManuallyDrop` thread-local that is **never dropped**.
  2. Both `--app` (`app.rs:928`, `app/com.rs:57`, `app/classic_com.rs:39`) and `--engine` (`main.rs:232-242`) adopt the active `Rc<RefCell<HostSession>>` into `DEFAULT_RUNTIME.domain` (`calc-host/src/runtime/exec.rs:77`) and install `session.set_workbook_event_observer(Some(observer))`.
  3. `WorkbookAutomation::observer` (`calc-host/src/automation.rs:757-762`) stores a **strong `Rc<Projection>`** inside `AutomationObserver { model: Rc<WorkbookAutomation>, events: Rc<dyn EventSource> }`.
  4. Neither `SkinHost` (which has no `Drop` impl), `App` (`app.rs:1129`), nor `--engine`'s `run()` (`main.rs:305`) detaches the active workbook from `DEFAULT_RUNTIME` or clears `session.set_workbook_event_observer(None)` before `drop(shell)`.
  5. Consequently, when `Shell::drop` executes `self.set_object_handler(None); DestroyWindow(self.root); CoUninitialize();` (`shell.rs:457-466`), `DEFAULT_RUNTIME.domain` → `HostSession` → `AutomationObserver` still keeps **`Rc<Projection>` alive**:
     - `Projection::drop` (`calc-com-host/src/projection.rs:579-596`) **never runs** before `CoUninitialize()`, leaking `Projection`, `XllHost`, `Office`, `NativePanes` (`TaskPane` ActiveX HWNDs & ATL containers), `connections`, `foreign` `IDispatch` pointers, and `application_wrapper`.
     - If any subsequent code or test on the same STA thread later releases or detaches that workbook from `DEFAULT_RUNTIME` after `CoUninitialize()`, `Projection::drop` and `TaskPane::drop` invoke COM `IUnknown::Release()` and `DestroyWindow()` on an uninitialized COM apartment / destroyed parent window (UB / access violation).
- **Code Reference:**
  - `DnaCalc/crates/calc-host/src/automation.rs:757-762` (`WorkbookAutomation::observer` holding strong `events: Rc<dyn EventSource>`).
  - `DnaCalc/crates/calc-host/src/automation/books.rs:134-137, 241-243` (`DEFAULT_RUNTIME` never dropped).
  - `DnaCalc/apps/dna-calc-desktop/src/main.rs:232-242, 297-306` (`--engine` never detaches `workbook`).
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:928, 1125-1131`, `app/com.rs:57`, `app/classic_com.rs:39` (`--app` never detaches active Classic/provisional workbook before `drop(shell)`).
  - `DnaCalc/platform/calc-platform-desktop/src/shell.rs:453-468` (`Shell::drop`).
- **Minimal Fix:**
  1. Either hold `Weak<Projection>` inside an `EventSource` adapter (matching `calc-hosting-ffi/src/com.rs:103` `Sinks(RefCell<Weak<Projection>>)`!) so `HostSession` never keeps `Projection` alive, **and**
  2. Explicitly clear `session.set_workbook_event_observer(None)` and call `HostRuntime::thread_default().detach_workbook(id)` for every open workbook in `dna-calc-desktop/src/app.rs` (before `drop(app); drop(shell);`) and `dna-calc-desktop/src/main.rs` (via an RAII guard before `shell` drops).

---

### [HIGH] Missing `fnclex` Before Restoring Caller x87 Control Word Causes `#MF` (`SIGFPE` / `STATUS_FLOAT_*`) Crashes Across FFI/COM/XLL Boundaries (`DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:39-45, 73-76, 96-102, 125-130, 151-156, 177-182, 203-208, 274-278, 298-304, 343-348, 401-407, 424-430, 449-455, 473-479, 498-505, 529-540, 576-587, 613-617`)

- **Failure Mechanism:**
  All 18 hardware x87 inline assembly routines in `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs` (invoked on x86/x86_64 by `calc-ffi-functions`, `calc-ffi-formulas`, `calc-hosting-ffi` / `dnacalc.dll` COM, and `calc-xll-host` worksheet function callbacks) follow the exact pattern:
  ```asm
  fnstcw word ptr [{save}]
  fldcw word ptr [{core}]    ; CW_CORE = 0x133F (all 6 exceptions masked)
  ...                        ; x87 operations (fpatan, fmulp, fdiv, fyl2x, f2xm1, fstp)
  fldcw word ptr [{save}]    ; restores caller's CW WITHOUT clearing x87 status word!
  ```
  1. When a C/C++/Delphi/Fortran/Python/.NET host or a native XLL calls into DNA Calc on x86/x86_64 with **any x87 exception unmasked** in its FPU control word (e.g., `IM`, `ZM`, `OM`, `UM`, or `PM` cleared via `_controlfp_s` / `feenableexcept` / Delphi default RTL), `x87.rs` temporarily masks exceptions via `CW_CORE = 0x133F`.
  2. The x87 instructions (`fpatan`, `fmulp`, `fdiv`, `fyl2x`, `f2xm1`, `fstp`) set sticky exception flags (`PE` precision/inexact on nearly every non-exact operation, plus `UE`/`OE`/`ZE`/`IE` on edge inputs) in the **x87 Status Word (`SW`)**.
  3. `fldcw word ptr [{save}]` restores the caller's unmasked control word **without executing `fnclex`** (or restoring a saved `fnstenv` environment). Because an unmasked exception bit is now simultaneously `0` in `CW` and `1` in `SW` (`ES = 1`), the **very next waiting x87 instruction** (either in the host or in the next `x87.rs` block) immediately raises hardware `#MF` → **`SIGFPE` on Linux / `STATUS_FLOAT_*` SEH crash on Windows**.
- **Code Reference:**
  - `DnaCalc/crates/calc-func/src/ported/excel_numeric/x87.rs:27` (`CW_CORE = 0x133F`), lines `38-51, 72-80, 95-108, 124-136, 150-162, 176-188, 202-214, 273-285, 297-311, 342-355, 400-412, 423-435, 448-460, 472-484, 497-510, 528-546, 575-593, 612-621`.
- **Minimal Fix:**
  Insert `"fnclex"` immediately before `"fldcw word ptr [{save}]"` in every x87 `asm!` block (or save/restore the full x87 environment around the block via `fnstenv`/`fldenv` if preserving pre-existing caller masked sticky flags is required; note `fnclex` before `fldcw` guarantees no spurious `#MF` trap from DNA Calc's masked x87 computation).

---

### [HIGH] Surrogate IPC Resource Exhaustion, `Refusal::Parent` Deadlock, Broken-Pipe Stall & UI Freeze (`DnaCalc/platform/calc-platform-desktop/src/surrogate.rs:52-69, 99-103`; `DnaCalc/apps/dna-onecalc-desktop/src/surrogate.rs:261-290, 593-603, 628-637, 720-751`)

- **Failure Mechanism:**
  Auditing every caller of `calc-surrogate-wire` (`platform/calc-platform-desktop/src/surrogate.rs` and `apps/dna-onecalc-desktop/src/surrogate.rs`) reveals four concrete IPC concurrency/liveness/DoS bugs (violating Pass 2-05 Assumptions #3b and #3c):
  1. **Unbounded channel & batch-drain before frame inspection (`platform/calc-platform-desktop/src/surrogate.rs:53-69, 99-103`):** `StreamWire::new` spawns a reader thread feeding an **unbounded `mpsc::channel()`** (and panics via `.expect(...)` at `L69` if thread creation fails). `StreamWire::receive` (`L99-103`) drains *every* queued chunk into a single contiguous `Vec<u8>` and passes it straight to `self.link.receive(&bytes)` → `Decoder::push` before `next()` ever inspects `MAGIC` or `LIMIT` (`512 MiB`). A spamming surrogate exhausts controller RAM before a single frame header is validated.
  2. **Permanent surrogate deadlock & `ControllerLink::refused` leak on `Refusal::Parent` (`apps/dna-onecalc-desktop/src/surrogate.rs:261-290, 630-637`):** `Remote::take` (`L630-637`) records `Incoming::Refused(refusal)` in an unbounded `self.refused: Vec<Refusal>`, **never calling `self.link.decline_callback(request)`** for `Refusal::Parent { request, .. }`. As a result, `ControllerLink::refused` leaks forever (`calc-surrogate-wire/src/lib.rs:686`) **and** `SurrogateEnd::ask` (`surrogate.rs:261-290`, which has no timeout) blocks forever waiting for `CallbackReply` or `Declined` that will never arrive.
  3. **Broken-pipe silent stall in `take_events()` / `still_busy()` (`surrogate.rs:593-603, 740-751`):** Both functions execute `if let Received::Bytes(bytes) = self.wire.receive(Duration::ZERO)` and **silently ignore `Received::Closed`**. If the surrogate exits or crashes while `self.late.is_some()` (after a timeout), `still_busy()` never notices the closed pipe and keeps returning `true` (`STILL_BUSY`) on every subsequent `Remote::call` (`L766`) and `close_requested` (`L801`).
  4. **UI freeze under event spam & dropped `CLOSE` in `SurrogateEnd::ask` (`surrogate.rs:280-282, 720-734`):** `Remote::exchange` invokes `pump()` **only** on `Received::Quiet` (`L722-728`). A surrogate emitting `Event` frames faster than 10 ms prevents `Received::Quiet` from ever occurring, freezing the controller's Windows message loop and preventing the user from clicking Stop (while growing `self.events` unboundedly at `L628`). Meanwhile, `SurrogateEnd::ask` (`L280-282`) discards any non-matching `SurrogateIncoming` frame (including `Request::CLOSE`), stalling graceful shutdown until `FINISH_LIMIT` hard-kills the job.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/surrogate.rs:52-69, 86-104` (`StreamWire::new`, `StreamWire::receive`).
  - `DnaCalc/apps/dna-onecalc-desktop/src/surrogate.rs:254-291` (`SurrogateEnd::ask`), `593-603` (`take_events`), `619-647` (`take`), `651-751` (`exchange`, `still_busy`).
- **Minimal Fix:**
  1. Replace `mpsc::channel()` in `StreamWire::new` with `mpsc::sync_channel(64)` (returning `Result<Self, String>` on thread spawn failure) and cap `StreamWire::receive` to at most one bounded chunk (e.g., 256 KiB) per call so callers drain `next()` incrementally.
  2. In `Remote::take`, immediately reply with `self.link.decline_callback(request)` and send it on `Refusal::Parent { request, .. }`, and cap `self.refused` and `self.events`.
  3. Handle `Received::Closed` in `take_events()` and `still_busy()` by calling `self.fail("the add-in process ended".into())`.
  4. In `Remote::exchange`, invoke `pump()` periodically (e.g., every 10 ms elapsed) regardless of whether `Received::Bytes` or `Received::Quiet` arrived; in `SurrogateEnd::ask`, queue any incoming `SurrogateIncoming::Request` frames for `run_surrogate` instead of dropping them.

---

### [HIGH] Positive Win32 Error Code Returned as `HRESULT`, Re-entrant `NativePanes::open` `RefCell` Panic, and Unfiltered ActiveX Instantiation (`DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:63-136, 144-162`; `DnaCalc/crates/calc-com-host/src/office/panes.rs:80-102`; `DnaCalc/apps/dna-calc-desktop/src/app/native_panes.rs:43-64, 91-115`)

- **Failure Mechanism:**
  Three cross-boundary defects exist across `calc-com-host::office::panes` ↔ `dna-calc-desktop::native_panes` ↔ `calc-platform-desktop::task_pane`:
  1. **Positive Win32 error code returned as COM `HRESULT` (`task_pane.rs:120-122`, `panes.rs:94-96`):** When `CreateWindowExW` fails, `TaskPane::new` returns `Err(unsafe { GetLastError() } as i32)`. Win32 error codes are **non-negative** (`>= 0`, e.g. `5`, `1400`, or `0`), NOT negative `HRESULT`s (`0x8007_xxxx` via `HRESULT_FROM_WIN32`). `Office::create_pane` (`panes.rs:96`) returns `Err(AutoError::Status(code))` verbatim; COM callers check `SUCCEEDED(hr)` (`hr >= 0`), treating a failed `CreateCTP` as **succeeded** with a null/uninitialized out-pointer.
  2. **Re-entrant `RefCell` `BorrowMutError` panic in `NativePanes::create` / `delete` (`native_panes.rs:43-64, 95, 110`):** `NativePanes::follow` (`L43`) holds `self.open.borrow_mut()` across `pane.window.show(...)` (`L49`, `L58`). `TaskPane::show` (`task_pane.rs:152, 158`) calls Win32 `SetWindowPos`/`ShowWindow`, synchronously dispatching `WM_SIZE`/`WM_WINDOWPOSCHANGING`/ActiveX `IOleInPlaceObject::SetObjectRects` into the ActiveX control on the STA thread. As `native_panes.rs:100-101` acknowledges for `change()` (*"The add-in's control can ask for it while its window is being moved"*), the ActiveX control can synchronously re-enter `ICTPFactory::CreateCTP` or `_CustomTaskPane::Delete` during `show()`. Both `NativePanes::create` (`L95`) and `NativePanes::delete` (`L110`) call unconditional `self.open.borrow_mut()`, triggering a `BorrowMutError` panic.
  3. **Unfiltered ActiveX `CoCreateInstance` & `atl.dll` handle leak (`panes.rs:83-91`, `task_pane.rs:65-72, 86-94`):** Neither `Office::create_pane` nor `TaskPane::new` filters or validates `control` (ProgID/CLSID) against Office ActiveX kill-bits or control categories before `CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)`. Additionally, `atl()` (`task_pane.rs:65-72`) calls `LoadLibraryExW(w!("atl.dll"), ...)` on every pane creation without caching or `FreeLibrary`, leaking an `HMODULE` refcount per pane and calling `GetProcAddress(NULL, ...)` (searching the host `.exe`) if `LoadLibraryExW` returns null.
- **Code Reference:**
  - `DnaCalc/platform/calc-platform-desktop/src/task_pane.rs:63-79` (`atl`), `84-136` (`TaskPane::new`), `144-162` (`TaskPane::show`).
  - `DnaCalc/crates/calc-com-host/src/office/panes.rs:80-102` (`Office::create_pane`).
  - `DnaCalc/apps/dna-calc-desktop/src/app/native_panes.rs:36-72` (`NativePanes::follow`), `91-115` (`impl TaskPanes for NativePanes`).
- **Minimal Fix:**
  1. Convert `GetLastError()` with `HRESULT_FROM_WIN32` (`if err == 0 { E_FAIL } else { ((err & 0xFFFF) | 0x8007_0000) as i32 }`) in `task_pane.rs:121`, and in `Office::create_pane` (`panes.rs:96`) normalize any non-negative error code to `E_FAIL`.
  2. In `NativePanes::follow`, avoid holding `self.open.borrow_mut()` across `pane.window.show(...)` (collect pending show updates, release the borrow, then apply them — or use `try_borrow_mut()` and queue deferred ops in `create`/`delete`).
  3. Cache `atl()` in a `OnceLock` with an explicit `if atl.is_null() { return Err(E_FAIL); }` check, and check the Windows IE/Office COM Kill-Bit registry key (`HKLM\SOFTWARE\Microsoft\Internet Explorer\ActiveX Compatibility\{CLSID}`) / `CLSCTX_INPROC_SERVER` policy before `CoCreateInstance`.

---

### [HIGH] Cross-Crate `MacroSecurity::Guarded` Bypass Confirmed in `calc-hosting-ffi` (`dna_read_files_with` & `com.rs`) and `dna-calc-desktop --engine`, Plus Failed Privilege Downgrade on `ProgramAutomation` / `WorkbookAutomation` (`DnaCalc/crates/calc-hosting-ffi/src/lib.rs:175-200, 267-275`; `DnaCalc/crates/calc-hosting-ffi/src/com.rs:138-153`; `DnaCalc/apps/dna-calc-desktop/src/engine.rs:225-242`; `DnaCalc/crates/calc-host-vba/src/lib.rs:1249-1260`; `DnaCalc/crates/calc-host-vba/src/book.rs:335-343`)

- **Failure Mechanism:**
  Auditing **all five** production `install_application` / `install_application_in` callers and `Grant` propagation across the workspace completes and extends P2-04 Finding #2 and P2-06 Findings #1–#2:
  1. **Three of five `install_application*` callers install ungated file loaders:**
     - `apps/dnacalc/src/session.rs:373-387` (**SAFE**): explicitly gates `loader`/`saver` on `load.needs_unguarded() && cli.level != MacroSecurity::Unguarded`.
     - `crates/calc-skin-host/src/workbook_choices.rs:219-227` (**SAFE**): passes `loader: None, saver: None, grant: None`.
     - `apps/dna-calc-desktop/src/engine.rs:225-242` (**VULNERABLE**): installs raw `std::fs::read(&full)` with zero `MacroSecurity` check.
     - `crates/calc-hosting-ffi/src/com.rs:138-149` (**VULNERABLE**): installs raw `std::fs::read` + `std::fs::write` + `ProjectGrant::trust_all("dnacalc.dll", Guarded)`.
     - **`crates/calc-hosting-ffi/src/lib.rs:175-200` (`dna_read_files_with`, NEWLY CONFIRMED VULNERABLE):** When a C host configures `dna_set_macro_level(engine, GUARDED)` and installs `dna_read_files_with(engine, host_reader, user)`, `ApplicationOptions::loader` invokes `read(user, path, sink)` with **no check** against `self.level.get()`. Because `Factory::read` (`calc-host-vba/src/book.rs:338-340`) falls back to `options.loader` whenever `read(path)` returns `None` or `Err`, a `Guarded` workbook macro calling `Workbooks.Open` or `Workbooks.Add(Template:=...)` invokes the host's C file reader directly.
  2. **`Grant` downgrade on `ProgramAutomation` (`com.rs:152-153`) and `WorkbookAutomation` (`calc-hosting-ffi/src/lib.rs:267-275`):**
     - `ProgramAutomation` (`calc-host/src/automation/program.rs:80, 108, 201-204`) properly isolates its own `Actor::Face` (`Grant::new(Unguarded, Local)`) `WorkbookAutomation` scopes from the workbook's VBA execution (`events.automation`), and `Surroundings::run` (`calc-hosting-ffi/src/lib.rs:101-102`) likewise transitions into `book.run_procedure` (`events.automation`).
     - **However**, because `calc-host-vba/src/lib.rs:1249-1260` creates `events.automation` via `WorkbookAutomation::with_runtime(...)` (`PolicyChecker::default()` → **`MacroSecurity::Unguarded`**) for every non-`.xlam` workbook (`.xlsm`/`.xlsb`/`.xltm`), the privilege boundary **never actually downgrades to `Guarded`** on the Excel object model when entering VBA macros or `Workbook_Open` events from either `dnacalc.dll` COM (`ProgramAutomation`) or `dnacalc.h` (`dna_member`).
- **Code Reference:**
  - `DnaCalc/crates/calc-hosting-ffi/src/lib.rs:175-200, 267-275` (`Application::runtime`, `Application::open`).
  - `DnaCalc/crates/calc-hosting-ffi/src/com.rs:138-153` (`application`).
  - `DnaCalc/apps/dna-calc-desktop/src/engine.rs:225-242` (`install_workbook_loader`).
  - `DnaCalc/crates/calc-host-vba/src/lib.rs:1249-1260` (`prepare_with_compile`).
  - `DnaCalc/crates/calc-host-vba/src/book.rs:335-343` (`Factory::read`).
- **Minimal Fix:**
  Enforce `MacroSecurity` centrally in `calc-host-vba/src/lib.rs:1249-1260` (always use `WorkbookAutomation::with_caller` with the grant's `MacroSecurity` level for all formats, not only `Xlam`) and in `calc-host-vba/src/book.rs:335-343` (pass caller `MacroSecurity` / `Actor` to `BookFactory` and refuse `options.loader`/`options.saver` whenever an `Actor::Macro` with `Guarded`/`Off` is executing), and gate the loaders in `engine.rs`, `com.rs`, and `calc-hosting-ffi/src/lib.rs`.

---

### [MEDIUM] COM `IDispatch` Reference Leak in `calc-vba::SpreadsheetHost::bind_native_dispatch_*` When `self.com` Is `None` (`DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-868` ↔ `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:451-469`)

- **Failure Mechanism:**
  Pass 2-06 Assumption #3 asked whether `ComHal::bind_native_dispatch_*` transfers an owning COM reference or borrows `dispatch`. Direct inspection of `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:451-468` confirms it **transfers ownership** of one retained COM `IDispatch*` reference:
  > `/// dispatch must be null or carry one retained IDispatch reference owned by the caller.`
  > `unsafe { ObjectRef::from_raw_iunknown_owned(dispatch.cast()) }`
  However, in `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-868`:
  - `SpreadsheetHost::bind_native_dispatch_object_variant` (`L840-847`) and `bind_native_dispatch_value` (`L863-867`) return `Err(OutsideRule::NoNativeObject.refuse())` when `self.com` is `None` **without calling `IUnknown::Release` on non-null `dispatch`**, permanently leaking the caller's COM refcount.
- **Code Reference:**
  - `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-868` (`bind_native_dispatch_object_variant`, `bind_native_dispatch_value`).
  - `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:451-469` (`bind_native_dispatch_result`).
- **Minimal Fix:**
  When `self.com` is `None` and `!dispatch.is_null()` (on `#[cfg(windows)]`), release the transferred `IDispatch` reference via `calcvba_com::release_dispatch` (or `IUnknown::from_raw(dispatch)` immediately dropped) before returning `Err(OutsideRule::NoNativeObject.refuse())`.

---

### [MEDIUM] Poisoning Cascade in `calc-xll-host` (`async_return` → `take_async_returns`), Re-entrant `RefCell` Panics in `calc-hosting-ffi`, and Error-Path Session Adoption Leak in `Factory::create` (`DnaCalc/crates/calc-xll-host/src/callbacks.rs:659-670`; `DnaCalc/crates/calc-xll-host/src/native.rs:655-668`; `DnaCalc/crates/calc-hosting-ffi/src/lib.rs:338-349, 563, 583, 617`; `DnaCalc/crates/calc-host-vba/src/book.rs:278-307`)

- **Failure Mechanism:**
  Three cross-boundary error/re-entrancy hazards were confirmed by tracing callback and error paths:
  1. **Mutex poison cascade & double-panic abort (`calc-xll-host/src/callbacks.rs:659-670`, `native.rs:655-668`):** `async_return` (invoked on arbitrary native XLL background threads via `MdCallBack12`) holds `completion.result.lock().unwrap()` across `from_oper(args[1], ...)` (`L668`). If `from_oper` panics on malformed native memory, `dispatch`'s `catch_unwind` catches it while leaving `completion.result` **poisoned**. On the next STA tick, `XllHost::take_async_returns` (`native.rs:663`) calls `held.completion.result.lock().unwrap()` **while holding `self.state.borrow()`**, panicking the desktop UI thread and double-panicking (aborting the process) when unwinding hits `XllHost::drop` (`native.rs:828`).
  2. **Re-entrant `book.session.borrow_mut()` panics in `calc-hosting-ffi` (`calc-hosting-ffi/src/lib.rs:338-349, 563, 583, 617`):** `Book::member` (`L338`) holds `self.session.borrow_mut()` across `with_event_session` → `Surroundings::run` → VBA macro → `dna_define` / `dna_read_files_with` C host callbacks. Unlike `dna_workbook_close` (`L537`, which checks `try_borrow_mut()` and returns `DNA_BAD_ARGUMENT`), `dna_enter` (`L563`), `dna_set` (`L583`), `projected`/`dna_get` (`L617`), and `Book::member` (`L338`) call unconditional `.borrow_mut()`, panicking with `BorrowMutError` (caught by `on_book` as opaque `DNA_FAILED` instead of a clean re-entrancy refusal).
  3. **Orphaned `HostSession` adoption leak on `Factory::create` error (`calc-host-vba/src/book.rs:278-307`):** `Factory::create` calls `let id = runtime.adopt(session.clone());` (`L279`) *before* `prepare_file_project_with_events` (`L282`) and `prepare_plain_workbook` (`L299`). If either returns `Err(...)`, `id` is never detached via `runtime.release_session(id)`, leaving the failed `HostSession` permanently leaked inside `runtime.domain` and `runtime.windows`.
- **Code Reference:**
  - `DnaCalc/crates/calc-xll-host/src/callbacks.rs:659-670` (`async_return`), `DnaCalc/crates/calc-xll-host/src/native.rs:653-670` (`take_async_returns`).
  - `DnaCalc/crates/calc-hosting-ffi/src/lib.rs:338-349, 537, 563, 583, 617`.
  - `DnaCalc/crates/calc-host-vba/src/book.rs:278-307` (`Factory::create`).
- **Minimal Fix:**
  1. In `async_return`, evaluate `from_oper(args[1], ...)` **before** locking `completion.result` (after checking `active` atomically), and in `take_async_returns` handle poison via `match held.completion.result.lock() { Ok(g) => ..., Err(_) => Some(Err("async completion poisoned".into())) }` after releasing `self.state.borrow()`.
  2. In `calc-hosting-ffi`, replace `book.session.borrow_mut()` with `book.session.try_borrow_mut().map_err(|_| bad("the workbook is busy"))?`.
  3. In `Factory::create`, guard `id` with a small scope-exit rollback that calls `runtime.release_session(id)` if `create` returns `Err`.

---

## Pass 2 Cross-Crate Assumption Verification Table

| Source & Assumption | Verified Against (Files & Lines) | Verdict | Notes / Linked Finding |
|---|---|---|---|
| **P2-04 #1:** `ApplicationOptions::{loader,saver,grant}` macro security enforcement across all `install_application*` callers | `apps/dnacalc/src/session.rs:373-387`; `crates/calc-skin-host/src/workbook_choices.rs:219-227`; `apps/dna-calc-desktop/src/engine.rs:225-242`; `crates/calc-hosting-ffi/src/com.rs:138-149`; `crates/calc-hosting-ffi/src/lib.rs:175-200` | **VIOLATED (3 of 5 callers)** | `dnacalc` and `calc-skin-host` are gated; `dna-calc-desktop --engine`, `calc-hosting-ffi/com.rs`, and `calc-hosting-ffi/lib.rs` (`dna_read_files_with`) all bypass `MacroSecurity::Guarded`. See Pass 3 HIGH #7. |
| **P2-04 #2a:** `ProgramAutomation` / `WorkbookAutomation` with `Grant(Unguarded, Local)` downgrades privilege on entering VBA macros/events | `crates/calc-host/src/automation/program.rs:80, 108, 201-204`; `crates/calc-hosting-ffi/src/lib.rs:101-102, 267-275`; `crates/calc-host-vba/src/lib.rs:1249-1260` | **VIOLATED** | `ProgramAutomation` and `Surroundings` separate `Actor::Face` from `events.automation`, but `calc-host-vba/src/lib.rs:1249-1260` leaves `events.automation` at `PolicyChecker::default()` (`Unguarded`) for all non-`.xlam` workbooks. See Pass 3 HIGH #7. |
| **P2-04 #2b:** `HostRuntime::adopt`/`detach_workbook` & `WorkbookEvents::adopt_shared` create no `Rc` cycles on `dna_workbook_close` | `crates/calc-hosting-ffi/src/lib.rs:252-260, 542-549`; `crates/calc-host-vba/src/book.rs:198-210`; `crates/calc-host/src/automation/books.rs:499-528` | **VERIFIED (with error-path leak)** | `dna_workbook_close` detaches `OwnedBook` & `domain` cleanly (no `Rc` cycle). However, `Factory::create` (`book.rs:279-307`) leaks adopted sessions on project-load error (Pass 3 MEDIUM #9) and `dna-calc-desktop` leaks `Projection` into `DEFAULT_RUNTIME` (Pass 3 CRITICAL #3). |
| **P2-04 #2c:** `Book::member` (`with_event_session` → `Surroundings::run` → `with_lent_session`) re-entrancy on `book.session` | `crates/calc-hosting-ffi/src/lib.rs:89-114, 338-349, 537, 563, 583, 617`; `crates/calc-host/src/automation.rs:780-811` | **PARTIALLY VIOLATED** | `with_event_session` → `Surroundings::run` → `book.run_procedure` does not itself re-borrow `book.session`, but any `dna_define`/`dna_read_files_with` C callback calling `dna_enter`/`dna_set`/`dna_get`/`dna_member` panics on `book.session.borrow_mut()`. See Pass 3 MEDIUM #9. |
| **P2-04 #3a:** `calc-object-model` descriptor vtable parameter types match `calc-com-host/generate.rs` ABI classes | `crates/calc-object-model/descriptor/{excel,office,addin-designer,accessibility,msforms}.json`; `crates/calc-com-host/generate.rs:7-18, 154-287` | **VERIFIED** | Mechanically checked all 360 generated vtable interfaces: every by-value parameter is in `{BOOL, BSTR, I4, INT, R8, VARIANT}` (zero structs, `DECIMAL`, `I8`, `UI4`). |
| **P2-04 #3b:** `Window` has complete generated vtable & `typeinfo::own_iid` is `TKIND_DISPATCH`-only | `crates/calc-object-model/descriptor/excel.json` (`Window`: `vtable_slots = 7`); `crates/calc-com-host/src/typeinfo.rs:91-98` | **VERIFIED** | `Window` has `vtable_slots == 7` (empty `7..7` range, always generated); `typeinfo::build` creates every interface as `TKIND_DISPATCH` with `TYPEFLAG_FDISPATCHABLE`. |
| **P2-04 #3c:** `ObjectModel::invoke`/`released` lease accounting & no `State::wrappers.borrow_mut()` re-entrancy | `crates/calc-com-host/src/runtime.rs:252-260`; `crates/calc-host/src/automation.rs:2274-2287`; `crates/calc-host/src/automation/program.rs:316-322` | **VERIFIED** | `runtime::destroy` drops `state.wrappers.borrow_mut()` at `L255` before calling `model.released` at `L258`; `WorkbookAutomation::released` and `ProgramAutomation::released` only update `runtime.leases` without re-entering COM wrappers. |
| **P2-04 #4a:** `RtdNotices` is 100% thread-safe (`Send + Sync`), lock-free, panic-free | `crates/calc-xll-host/src/rtd.rs:79-126`; `crates/calc-com-host/src/rtd_native.rs:28-56` | **VERIFIED** | `RtdNotices` holds only `AtomicBool`/`AtomicI32`/`AtomicU64` + monotonic `OnceLock<Instant>`, completely lock-free and panic-free. |
| **P2-04 #4b:** `XllHost` methods called from `calc-com-host/src/application.rs` are re-entrancy-safe | `crates/calc-com-host/src/application.rs:43-58`; `crates/calc-xll-host/src/native.rs:441-471, 698-723`; `callbacks.rs:140-161` | **VERIFIED (except `XllHost::drop` poison/borrow)** | `run_variant` drops `self.state.borrow()` at `L457` before `invoke_run`; `try_with_workbook_context` withdraws `FRAME` before invoking closure. (Panic-in-`Drop` on active `state` borrow was flagged in P2-05 #4; poison cascade in `take_async_returns` in Pass 3 MEDIUM #9.) |
| **P2-04 #5a:** STA init/teardown order (`CoInitializeEx` → `Projection` → `LocalAutomation` → drop `LocalAutomation` → drop `Projection` → `CoUninitialize`) | `apps/dna-calc-desktop/src/app.rs:199-252, 1124-1131`; `apps/dna-calc-desktop/src/main.rs:197-306`; `platform/calc-platform-desktop/src/shell.rs:145, 453-468` | **VIOLATED** | `LocalAutomation` drops before `AddinHost`, **but** `DEFAULT_RUNTIME` → `HostSession` → `AutomationObserver` holds a strong `Rc<Projection>` past `Shell::drop` / `CoUninitialize()`. See Pass 3 CRITICAL #3. |
| **P2-04 #5b:** `TaskPanes::{create,change,delete}` obey non-reentrancy and HRESULT contracts | `apps/dna-calc-desktop/src/app/native_panes.rs:43-64, 91-115`; `platform/calc-platform-desktop/src/task_pane.rs:63-162`; `crates/calc-com-host/src/office/panes.rs:80-102` | **VIOLATED** | `TaskPane::new` returns positive Win32 error codes as `HRESULT`, and `NativePanes::follow` holds `open.borrow_mut()` across synchronous `SetWindowPos`/`ShowWindow` while `create`/`delete` call `.borrow_mut()`. See Pass 3 HIGH #6. |
| **P2-04 #5c:** `calc_xml::RibbonDocument::parse` bounded & panic-free on untrusted COM XML | `crates/calc-com-host/src/ribbon.rs:35-38`; `crates/calc-xml/src/ribbon.rs:95-127, 200-281`; `crates/calc-xml/src/xml.rs:21-29, 659-665` | **VERIFIED** | Although `RibbonKind::accepts` allows `Box`/`Menu` nesting, `calc-xml::XmlReader` enforces `max_depth: 256` and bounds attributes per element, preventing stack overflow. |
| **P2-05 #1:** `calc_addin_host::prepare_process` (`unsafe set_var`) called strictly single-threaded before any thread spawn | `apps/dna-calc-desktop/src/main.rs:322-327`; `apps/dna-onecalc-desktop/src/main.rs:360-365` | **VERIFIED** | Both Windows binaries call `calc_addin_host::prepare_process()` as the very first statement of `main()` before `run()` or any thread spawn. |
| **P2-05 #2:** `AddinHost` drop ordering vs `Shell` (`set_object_handler` strong `Rc<Projection>`) | `crates/calc-addin-host/src/host.rs:77-78, 712-717`; `platform/calc-platform-desktop/src/shell.rs:457-466`; `apps/dna-onecalc-desktop/src/app.rs:1019-1022, 1074-1076` | **VERIFIED for `dna-onecalc-desktop`; VIOLATED in `dna-calc-desktop`** | `Shell::drop` clears `set_object_handler(None)` at `L457` before `DestroyWindow`/`CoUninitialize`, which drops `Projection` cleanly in `dna-onecalc-desktop`; in `dna-calc-desktop`, `DEFAULT_RUNTIME` still keeps `Projection` alive (Pass 3 CRITICAL #3). |
| **P2-05 #3:** `calc-surrogate-wire` callers enforce `limit`, incremental `next()` draining, and `decline_callback` for `Refusal::Parent` | `platform/calc-platform-desktop/src/surrogate.rs:52-104`; `apps/dna-onecalc-desktop/src/surrogate.rs:53, 261-290, 593-647, 720-751` | **VIOLATED** | `LIMIT = 512 MiB` is safe from 32-bit overflow, **but** `StreamWire` uses an unbounded channel & drains all chunks into `Decoder::push` before `next()`, and `Remote::take` never calls `decline_callback` for `Refusal::Parent` (deadlocking `SurrogateEnd::ask`). See Pass 3 HIGH #5. |
| **P2-05 #4 & P2-06 #7:** Browser Worker sandbox (`guest.js` & `BrowserWorker::serve_from`) | `crates/calc-js-host/src/browser_worker.js:34-40`; `apps/dna-calc-preview-worker/src/bin/dna-calc-preview-worker-web.rs:127-137` | **VERIFIED** | `browser_worker.js:34-40` deletes `fetch`, `importScripts`, `WebSocket`, `Worker`, etc. from `self` and its prototype chain before guest execution; web worker calls `BrowserWorker::serve_from` when `__dnaAddinWorker` is configured and refuses if `!crossOriginIsolated`. |
| **P2-05 #5 & #6:** `calc-xll-host` STA affinity, `FRAME` discipline & non-reentrant `XllHost::state` borrows | `crates/calc-xll-host/src/callbacks.rs:110-161, 321-344`; `worker.rs:267-368`; `native.rs:441-471, 653-670` | **PARTIALLY VIOLATED** | `FRAME` withdrawal and STA checks are sound; `async_return` → `take_async_returns` has a mutex poison cascade while holding `self.state.borrow()` (Pass 3 MEDIUM #9), and `worker.rs` / `callbacks.rs` issues from P2-05 #1, #4, #11 remain open. |
| **P2-05 #8:** Callers of `AddinHost::load_vba_addin` enforce `MacroSecurity` / `ProjectGrant` | `apps/dna-onecalc-desktop/src/host.rs:515-569`; `apps/dna-onecalc-desktop/src/addins.rs:73-84, 112-116` | **VIOLATED** | `dna-onecalc-desktop` performs zero `MacroPolicy` or MOTW check before calling `load_vba_addin_part` (and executes `Workbook_Open` under `PolicyMode::Full` even under `--macros off`). See Pass 3 CRITICAL #2. |
| **P2-06 #3:** `calc-vba` `bind_native_dispatch_*` COM refcount ownership in `CalcVBA` | `crates/calc-vba/src/runtime/spreadsheet.rs:835-868`; `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:451-469` | **VIOLATED** | `bind_native_dispatch_result` takes ownership of the caller's COM refcount; `spreadsheet.rs:846, 866` returns `Err` without releasing `dispatch` when `self.com` is `None`. See Pass 3 MEDIUM #8. |
| **P2-06 #4:** `HostObject::new_with_services` `identity` contract in `CalcVBA` | `CalcVBA/crates/calcvba-host-api/src/object.rs:181-229` | **VERIFIED** | `identity` is used strictly as an opaque non-null canonical identity pointer retained by `payload`/`services` `Rc`s, never dereferenced as a COM vtable. |
| **P2-06 #5:** `calcvba-office::ReadLimits` enforced before allocating on OVBA RLE streams | `CalcVBA/crates/calcvba-office/src/storage.rs:10-30, 490-550` | **VERIFIED** | Enforces `project_bytes` (16 MiB), `directory_bytes` (2 MiB), `modules` (1024), `module_bytes` (4 MiB), and cumulative `total_source_bytes` (16 MiB) via `checked_add`. |
| **P2-06 #8:** No caller bypasses `JsBackend::admit` (Boa gated to `Unguarded`) | `crates/calc-addin-host/src/js.rs:18-62` | **VERIFIED** | All production construction of `Boa` flows through `load_js_addin_on` → `JsBackend::admit(policy)?`, which refuses `Boa` under `Off` and `Guarded`. |
| **P2-06 #9:** `calc-office-js::manifest` callers validate URL schemes before WebView/file access | `crates/calc-skin-host/src/office_addins.rs:394-406`; `apps/dnacalc/src/office_page.rs:57-85` | **VERIFIED** | `calc-skin-host` resolves URLs strictly as in-archive `.zip` keys (rejecting `:`, `\`, `..`); `dnacalc/office_page.rs` enforces directory containment via `asset(&addin.root, &relative)` and `.html` extension. |
