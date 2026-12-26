# Pass 3 Concurrency, Async & Cross-Boundary Audit — Seam 3D: DNA Calc ↔ CalcVBA ↔ CalcForms Cross-Repo Runtime & Forms Seam

**Audit Date:** 2026-12-26  
**Scope Audited:**
- `DnaCalc` (`crates/calc-vba`, `crates/calc-host-vba`, `crates/calc-vba-debug`, `crates/calc-form-pane`, `crates/calc-form-drawing`, `crates/calc-doc`, `crates/calc-host`, `apps/dna-forms`, `apps/dna-calc-desktop`, `apps/dnacalc`)
- `CalcForms` (`crates/calcforms-pal`, `crates/calcforms-calcvba-adapter`, `crates/calcforms-pal-win`, `crates/calcforms-pal-web`, `crates/calcforms-bootstrap`)
- `CalcVBA` (`crates/calcvba-host`, `crates/calcvba-host-api`, `crates/calcvba-ir`, `crates/calcvba-hal`, `crates/calcvba-com`, `crates/calcvba-engine`, `crates/calcvba-vm3`, `crates/calcvba-debug-agent`, `crates/calcvba-office`, `crates/calcvba-ovba`)

**Summary Counts:** **0 CRITICAL**, **6 HIGH**, **2 MEDIUM**, **1 LOW** (9 verified cross-boundary findings + full Pass 2 Cross-Crate Assumption Verification Table).

---

## Cross-Boundary Findings

### 1. [HIGH] Untrusted ActiveX/Chart `<xdr:row>` / `<xdr:col>` 4.29-Billion-Iteration CPU DoS & Negative-Size Flow Across `calc-doc` → `calc-host` → `calc-host-vba` → `CalcForms` (`DnaCalc/crates/calc-doc/src/load/drawing.rs:745-757`, `DnaCalc/crates/calc-host/src/shapes.rs:881-916`, `DnaCalc/crates/calc-host-vba/src/lib.rs:1010-1012`)

- **Failure Mechanism:**
  Untrusted OpenXML drawing anchor coordinates flow without upper-bound validation from `calc-doc` into `calc-host`'s linear summation loop and onward into `CalcForms` code generation:
  1. `calc-doc/src/load/drawing.rs:745-757` (`point`) parses `<xdr:col>` and `<xdr:row>` as arbitrary `u32` (`0..=u32::MAX`) with no Excel sheet-dimension ceiling (`16,384` columns / `1,048,576` rows).
  2. On workbook/macro preparation (`DnaCalc/crates/calc-host-vba/src/lib.rs:1010-1012`, `calcforms_controls`), any worksheet ActiveX control with an anchor calls `host.anchor_rectangle(design.sheet, anchor)`.
  3. `DnaCalc/crates/calc-host/src/shapes.rs:881-891` computes the pixel/point position by iterating linearly over every column and row from `1` to `p.column` / `p.row`:
     ```rust
     let x = |p: &DrawingPoint| {
         (1..=p.column).map(|c| self.column_points(sheet, c)).sum::<f64>()
             + p.column_offset as f64 / EMU_PER_POINT
     };
     let y = |p: &DrawingPoint| {
         (1..=p.row).map(|r| self.row_points(sheet, r)).sum::<f64>()
             + p.row_offset as f64 / EMU_PER_POINT
     };
     ```
     A single crafted `<xdr:twoCellAnchor>` or `<xdr:oneCellAnchor>` containing `<xdr:row>4294967295</xdr:row>` (~30 bytes of XML) forces **4,294,967,295 iterations** of `self.row_points(sheet, r)` (each looking up `axis_layouts().get(...)`), completely hanging workbook loading on desktop STA, `dnacalc serve`, and browser WASM.
  4. Additionally, for `ChartAnchor::TwoCell { from, to }` (`shapes.rs:893-895`) when `to < from` (or negative offsets), `x(to) - x(from)` / `y(to) - y(from)` yields **negative `width` / `height`**, and for `OneCell` / `Absolute` negative `i64` extents yield negative sizes. `calcforms_controls` writes those values verbatim into `control.width`/`control.height`, which flow into `CalcForms/crates/calcforms-calcvba-adapter/src/office.rs:767-774` (generated VBA) and `designer::rewritten` (`designer.rs:1627-1638`, which writes negative sizes rejected on read-back).
- **Code Reference:**
  - `DnaCalc/crates/calc-doc/src/load/drawing.rs:745-757` (`point`), `759-780` (`anchor_shape`)
  - `DnaCalc/crates/calc-host/src/shapes.rs:881-916` (`HostState::anchor_rectangle`)
  - `DnaCalc/crates/calc-host-vba/src/lib.rs:1001-1019` (`calcforms_controls`)
- **Minimal Fix:**
  1. Clamp `DrawingPoint::column` to `<= 16_384` (Excel max column) and `DrawingPoint::row` to `<= 1_048_576` (Excel max row) in `calc-doc/src/load/drawing.rs:745-757` (and in `HostState::anchor_rectangle` as defense-in-depth).
  2. Replace the `O(row)` / `O(col)` per-cell loop in `HostState::anchor_rectangle` with `default_points * count + sum_over_explicit_axis_overrides` (iterating only over explicitly formatted/hidden rows/columns in `axis_layouts`, which is $O(\text{overrides})$ instead of $O(\text{row})$).
  3. Clamp `width` and `height` to `.max(0.0)` (and verify `.is_finite()`) before passing them to `CalcForms` `PersistedControl` in `calcforms_controls`.

---

### 2. [HIGH] 4.29-Billion-Iteration CPU & Memory DoS via Unbounded `LetterWidths::read` Ranges Across `dnacalc serve` / `MessageLink` → `calc-form-drawing` (`DnaCalc/crates/calc-form-drawing/src/lib.rs:241-244, 306-319`, `DnaCalc/apps/dnacalc/src/serve.rs:1198-1201`, `DnaCalc/crates/calc-vba/src/calcforms/message_link.rs:30-32`)

- **Failure Mechanism:**
  Both `dnacalc serve`'s WebSocket relay (`DnaCalc/apps/dnacalc/src/serve.rs:1198-1200`, running on per-connection socket threads) and `MessageLink::take` (`DnaCalc/crates/calc-vba/src/calcforms/message_link.rs:30-31`, running on the desktop WebView2 STA thread / browser worker) forward untrusted `@formletters\t<json>` payloads directly into `PageLetters::tell(widths)` → `LetterWidths::read(widths)`:
  ```rust
  let told: Told = serde_json::from_str(told).map_err(|error| error.to_string())?;
  let letters: Vec<char> =
      told.ranges.iter().flat_map(|[first, last]| *first..=*last).filter_map(char::from_u32).collect();
  ```
  1. **4.29-billion-iteration CPU DoS:** `told.ranges` enforces zero bounds on `*first..=*last`, `told.ranges.len()`, or total expanded `letters.len()`. A 60-byte WebSocket/IPC frame `@formletters\t{"ranges":[[0,4294967295]],"tables":[],"faces":[]}` iterates **`4,294,967,296` times** and collects all `1,112,064` Unicode scalar values (~4.4 MiB) before ever reaching the table-length check at line 250. Repeating `[0, 1114111]` 500 times allocates >2 GiB of `Vec<char>` and OOMs the host.
  2. **Cross-connection process-global overwrite:** `PageLetters::tell` (`calc-form-drawing/src/lib.rs:306, 317`) writes into a process-global `static PAGE_LETTERS: Mutex<Option<Arc<LetterWidths>>>` shared across all browser tabs / connections in `dnacalc serve`. Any connected client can overwrite or poison font metrics used by all other sessions on the server.
- **Code Reference:**
  - `DnaCalc/crates/calc-form-drawing/src/lib.rs:230-266` (`Told`, `LetterWidths::read`), `306-324` (`PAGE_LETTERS`, `PageLetters::tell`)
  - `DnaCalc/apps/dnacalc/src/serve.rs:1196-1201` (`relay`)
  - `DnaCalc/crates/calc-vba/src/calcforms/message_link.rs:29-35` (`MessageLink::take`)
- **Minimal Fix:**
  In `LetterWidths::read`, reject any range where `first > last` or `last > char::MAX as u32` (`0x10_FFFF`), compute total expanded character count with `checked_add` *before* allocating, and enforce hard ceilings (e.g., `ranges.len() <= 256`, total `letters <= 65_536`, `tables.len() <= 256`, `faces.len() <= 256`).

---

### 3. [HIGH] Cross-Repo COM Refcount Ownership Split on `bind_native_dispatch_*` Error Paths (`CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:789-836, 864-892`, `CalcVBA/crates/calcvba-com/src/windows_bridge.rs:552-569`, `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-868`)

- **Failure Mechanism:**
  The `ComHal::bind_native_dispatch_object_variant` / `bind_native_dispatch_value` unsafe ownership contract is contradictory across `CalcVBA` and `DnaCalc`:
  - `CalcVBA/crates/calcvba-hal/src/traits.rs:716-718` documents: *"Implementations that accept the pointer take ownership of that reference."*
  - `CalcVBA/crates/calcvba-engine/src/engine.rs:801-802` (`Engine::bind_native_dispatch_object_value`) documents unconditionally: *"the HAL takes ownership of that reference."*
  - `CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:814-815` asserts in its `SAFETY:` comment: *"the bridge takes ownership of that reference on success or failure."*
  - **Actual behavior on `Err`:**
    1. `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:846, 866`: when `self.com` is `None`, both methods return `Err(OutsideRule::NoNativeObject.refuse())` **without releasing `dispatch`** — leaking 1 COM `IDispatch` reference under the engine's unconditional-transfer contract.
    2. `CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:795-811, 871-889`: early returns on `!self.supports(capability)`, `!self.policy.allow_com_activation`, `!self.native_com_enabled()`, and `ensure_thread_com_apartment()?` all return `Err` **without releasing `dispatch`**, directly contradicting the `SAFETY:` comment on line 815.
    3. `CalcVBA/crates/calcvba-com/src/windows_bridge.rs:562-566`: calls `unsafe { crate::add_ref_dispatch(dispatch) }` **before** `register_app_object_shared(...)?`. If `register_app_object_shared` returns `Err` (e.g., poisoned mutex), neither the newly added registry reference nor the caller's transferred reference is released — **leaking 2 COM references**.
    4. Conversely, because `bind_host_dispatch_object` and `bind_native_dispatch_result` *do* take ownership when they succeed (or on partial failure), any caller that tries to call `IUnknown::Release(dispatch)` on `Err` risks **double-release UAF** if any downstream path already consumed the refcount, whereas a caller that does *not* release on `Err` leaks COM objects on policy/availability refusals.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-hal/src/traits.rs:711-751`
  - `CalcVBA/crates/calcvba-engine/src/engine.rs:799-817`
  - `CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:789-836, 864-892`
  - `CalcVBA/crates/calcvba-com/src/windows_bridge.rs:552-569`
  - `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-868`
- **Minimal Fix:**
  Standardize one unambiguous rule in `ComHal`: **caller retains ownership on `Err`, implementation takes ownership only on `Ok`** (the standard Rust/COM `Result` rule, matching `traits.rs:717`: *"Implementations that accept the pointer take ownership"*). Specifically:
  - In `windows_bridge.rs:562-566`, either call `register_app_object_shared` first (or release the extra `add_ref_dispatch` ref on `Err`), leaving the caller's original ref untouched on `Err`.
  - Update the misleading `SAFETY:` comments in `standard/com.rs:815` and `engine.rs:802` to state that ownership transfers only on `Ok`, and have all callers release `dispatch` on `Err` (or alternatively wrap `dispatch` in an owned `OwnedDispatch` RAII guard that auto-releases on every `Err` path across `standard/com.rs`, `windows_bridge.rs`, and `spreadsheet.rs`).

---

### 4. [HIGH] Cross-Repo Compiled Image ABI (`library.image` / `extra.image` / `forms.image`) Lacks Schema Digest, Revision Check & Declaration Parity, Plus Directory-Only `build.rs` Staleness (`CalcVBA/crates/calcvba-host/src/image.rs:9-59`, `CalcVBA/crates/calcvba-host/src/lib.rs:474-489`, `CalcVBA/crates/calcvba-ir/src/packed.rs:4-6`, `CalcForms/crates/calcforms-calcvba-adapter/build.rs:11-30`, `DnaCalc/apps/dna-forms/build.rs:10-40`)

- **Failure Mechanism:**
  `DnaCalc` loads build-time precompiled VBA bytecode images across three repositories: `CalcForms/build.rs` emits `library.image` and `extra.image` via `Module::to_image()`, `DnaCalc/apps/dna-forms/build.rs` embeds them into `forms.image`, and `DnaCalc/crates/calc-vba/src/runtime/mod.rs:362-367` loads `library.image` into `Module::load_project_with_compiled_references`. Direct inspection of `calcvba-host` and `calcvba-ir` proves four concrete ABI/staleness hazards:
  1. **No schema digest or compiler-revision tag on positional binary encoding:** `CalcVBA/crates/calcvba-ir/src/packed.rs:4-6` explicitly documents: *"It names nothing: a reader needs the types of the build that wrote it. The fields of a struct follow each other in their order."* Yet `CalcVBA/crates/calcvba-host/src/image.rs:9` checks only the static string `START = b"CalcVBA module 1\n"` and `calcvba-ir/src/image.rs:14-16` checks only `OX_IMAGE_FORMAT = "oxvba.ox-image"` and `OX_IMAGE_VERSION = 5`. Any change to struct field order, enum variant indices (`CalcInstr`, `CalcTy`, `Procedure`, `DocumentModule`), or `Skip`-attribute layout without manually bumping `START` / `OX_IMAGE_VERSION` causes opaque parse errors or **silent enum-variant / field misinterpretation** if `build.rs` and runtime resolve to different `CalcVBA` revisions.
  2. **Zero declaration-to-image parity verification in `load_project_with_compiled_references`:** `CalcVBA/crates/calcvba-host/src/lib.rs:474-489` compiles `manifest` against `manifest.reference_projects` (text declarations from `library.txt`) and blindly attaches the decoded `reference.program`s from `references: &[&[u8]]` without verifying that the image's project name, class/procedure counts, or procedure indices match `manifest.reference_projects`.
  3. **Directory-only `rerun-if-changed` in BOTH `build.rs` scripts:** `CalcForms/crates/calcforms-calcvba-adapter/build.rs:11-12` AND `DnaCalc/apps/dna-forms/build.rs:11` emit only `cargo:rerun-if-changed=vba` (directory path, not individual `.cls`/`.bas` files). Editing an existing VBA file in place does not update the directory mtime, allowing Cargo to skip `build.rs` while recompiling `include_str!` sources — creating an immediate mismatch between `library.txt` declarations and stale `library.image` / `forms.image` bytecode.
  4. **Active pin drift with zero mechanical enforcement:** `DnaCalc` pins `CalcVBA@94111d37` + `CalcForms@b99f5fac` across 8+ manifests, 1 commit behind `CalcVBA@23401755` + `CalcForms@cd7c5016`. Today Cargo avoids split revisions *solely* by coincidence (`CalcForms@b99f5fac` happens to pin `94111d37`). No `xtask` check enforces single-revision unification; an asymmetric bump of `CalcVBA` without `CalcForms` silently compiles `library.image` with revision A and loads it with revision B. *(Verified safe on `Mode::WindowsFaithful` portability: `Mode` is a compile-time diagnostic filter, not platform-specific bytecode, so `CalcProgram` IR is portable to `wasm32`.)*
- **Code Reference:**
  - `CalcVBA/crates/calcvba-host/src/image.rs:8-59` (`START`, `ModuleImage`, `read`)
  - `CalcVBA/crates/calcvba-host/src/lib.rs:458-489` (`to_image`, `from_image`, `load_project_with_compiled_references`)
  - `CalcVBA/crates/calcvba-ir/src/packed.rs:1-15` (positional field-less binary format)
  - `CalcVBA/crates/calcvba-ir/src/image.rs:13-22, 160-202` (`OX_IMAGE_VERSION = 5`, `verify`)
  - `CalcForms/crates/calcforms-calcvba-adapter/build.rs:11-37`
  - `DnaCalc/apps/dna-forms/build.rs:10-40`
  - `DnaCalc/crates/calc-vba/src/runtime/mod.rs:361-368`
- **Minimal Fix:**
  1. Compute a compile-time schema/ABI fingerprint in `calcvba-ir` + `calcvba-host` (e.g., hash of `CARGO_PKG_VERSION`, struct/enum schema constants, or `build.rs` hash of `calcvba-ir/src/*.rs` and `calcvba-host/src/image.rs`) and write/verify it in `image.rs` right after `START`, failing immediately with a clear ABI-mismatch error on any drift.
  2. In `load_project_with_compiled_references`, verify each decoded reference program's `unit_name`, class table, and exported procedure indices/signatures against `manifest.reference_projects`.
  3. Emit per-file `cargo:rerun-if-changed=<file>` for every `.cls`/`.bas` file in both `CalcForms/crates/calcforms-calcvba-adapter/build.rs` and `DnaCalc/apps/dna-forms/build.rs`, and add a check in `DnaCalc/tools/xtask` enforcing at most one `CalcVBA` and one `CalcForms` git revision in `Cargo.lock`.

---

### 5. [HIGH] Cross-Repo VBA Code Injection Chain Across `calcvba-office` → `calc-host-vba` → `calc-vba` → `CalcForms` (`CalcVBA/crates/calcvba-office/src/lib.rs:556-567`, `DnaCalc/crates/calc-host-vba/src/lib.rs:1195-1234`, `DnaCalc/crates/calc-vba/src/calcforms.rs:168-206, 239-250, 285-304`, `CalcForms/crates/calcforms-calcvba-adapter/src/{office.rs, sheet.rs}`)

- **Failure Mechanism:**
  Verifying Pass 2 P2-15 Assumption #1 across all four crates confirms an unbroken untrusted-input injection chain from `.xlsm`/`.xlsb` workbooks into generated VBA source:
  1. `CalcVBA/crates/calcvba-office/src/lib.rs:556-567` (`valid_name`) only rejects control characters and `/\:!"<>|?*` — explicitly permitting spaces, `'`, `()`, `.`, `,`, `=`, `&`, `+`, `-`, `:`, and VBA keywords in `module.name` (both form modules and worksheet modules).
  2. `DnaCalc/crates/calc-host-vba/src/lib.rs:1195-1234` passes untrusted `module.name` verbatim into:
     - `calcforms::compose(&module, ...)` (`:1197`) → `WorkbookForm::module_and_generated_lines` (`CalcForms/office.rs:272, 409`)
     - `calcforms::support_modules(...)` (`:1211`) → `office::support_modules` (`CalcForms/office.rs:747`: `Set NewForm = New {form}`)
     - `calcforms::sheet_controls_module(&sheet_controls)` (`:1233`) → `sheet::sheet_controls_module` (`CalcForms/sheet.rs:367-379`: `{module}.CalcFormsHostBuildControls`)
  3. **Additional unvalidated sinks found in `DnaCalc/crates/calc-vba/src/calcforms.rs` itself:**
     - `FormDesign::members()` (`calcforms.rs:168-177`) applies `is_name` **only** to `self.saved.missing`, leaving `self.saved.controls` and `control.pages` unfiltered, and `declare_members` (`calcforms.rs:245-247`) interpolates every returned name raw into `Public {name} As Object`.
     - `focus_events` (`calcforms.rs:285-304`) interpolates `PersistedControl.name` directly into `Private Sub {name}_{event}({parameters})\n    {name}_{handler}\nEnd Sub\n` (note: while `compose_sheet` calls `controls.members()?` first, which validates `control.name` via `office::valid_name`, `focus_events` itself assumes callers validated `controls.controls`).
     - In `calc-host-vba/src/lib.rs:1199-1202`: `compose_sheet` returning `Err` cleanly aborts `prepare_project_compiled` via `?` before mutating `HostState` or registering `WorkbookAutomation` (no partial state is left behind — verified clean on rollback).
- **Code Reference:**
  - `CalcVBA/crates/calcvba-office/src/lib.rs:536-567` (`Project::validate`, `valid_name`)
  - `DnaCalc/crates/calc-host-vba/src/lib.rs:1195-1234` (`prepare_project_compiled`)
  - `DnaCalc/crates/calc-vba/src/calcforms.rs:168-177` (`FormDesign::members`), `181-206` (`compose`), `239-250` (`declare_members`), `265-304` (`compose_sheet`, `focus_events`), `323-343` (`sheet_controls_module`, `support_modules`)
- **Minimal Fix:**
  Validate every form module name, worksheet module name, control name, and MultiPage page name against a strict VBA identifier rule (`is_ascii_alphabetic()` start, ASCII alphanumeric/`_` body, `<= 31`/`255` chars, non-keyword) at both the `DnaCalc/crates/calc-vba/src/calcforms.rs` boundary (`compose`, `declare_members`, `support_modules`, `sheet_controls_module`) and inside `CalcForms`'s `office.rs` / `sheet.rs` (returning `Err` instead of interpolating invalid identifiers).

---

### 6. [HIGH] VBA Debugger Break-Mode Re-Entrancy, Modal Dialog Stacking, Permanent Listener Death & UI-Thread Hang on Drop Across `dna-calc-desktop` ↔ `calc-vba-debug` ↔ `calcvba-debug-agent` (`DnaCalc/apps/dna-calc-desktop/src/app.rs:281-288, 524-551, 583-595, 731-739`, `DnaCalc/apps/dna-calc-desktop/src/vba_debug.rs:138-149`, `CalcVBA/crates/calcvba-debug-agent/src/transport.rs:200-208, 244-280, 318-323`)

- **Failure Mechanism:**
  Tracing the full debug-agent lifecycle between `dna-calc-desktop`, `calc-vba-debug`, and `CalcVBA/crates/calcvba-debug-agent` reveals four concrete concurrency, re-entrancy, and shutdown bugs:
  1. **Permanent debug-listener death on single transient peer I/O error (`calcvba-debug-agent/src/transport.rs:244-280, 318-323`):**
     `Listener::serve_stoppable` runs `while let Ok(link) = self.accept_with(&greeting, ...)`. Inside `accept_with`, `stream.set_nodelay(true)?` (`:253`), `stream.set_read_timeout(...)?` (`:255`), `stream.try_clone()?` (`:256-257`), and `write_message(&mut output, &Message::Hello(hello()))?` (`:275`) all propagate per-connection `io::Error`s with `?`. If an attaching peer disconnects right after sending `Attach` (producing `EPIPE`/`ECONNRESET` on `write_message`), `accept_with` returns `Err`, **terminating the `calcvba-debug-listener` thread permanently** while the rendezvous file remains on disk and `SessionDebugger` appears active.
  2. **UI STA thread blocked for 10 s (or indefinitely) inside `AttachPoint::drop` (`transport.rs:200-208, 255, 275`):**
     When `dna-calc-desktop` switches workbooks or closes, `sync_vba_debugging` (`app.rs:562, 570`) drops `VbaDebugging` → `SessionDebugger` → `AttachPoint::drop` → `Serving::stop()` on the UI STA thread. `Serving::stop()` sets `stopped = true`, opens a loopback wake connection (`connect_timeout(..., 1s)`), and calls **`thread.join()`** (`:206`). If any client is currently inside `accept_with`:
     - During `read_message` (`:258`), the OS accept queue accepts `Serving::stop`'s wake socket (`woken == true`) while the listener thread stays blocked in `read_message` for up to `10 seconds` (`self.handshake`) — freezing the UI thread.
     - During `write_message(&mut output, ...)` (`:275`), **no write timeout is ever set** on `output`! A local peer that sends `Attach` and stops reading stalls `write_message` until the kernel TCP buffer drains (potentially **indefinitely**), deadlocking `dna-calc-desktop` shutdown.
  3. **Modal `MessageBoxW` stacking & unguarded re-entrancy in `request_in_vba_break` (`dna-calc-desktop/src/app.rs:536-546`):**
     When VBA is stopped at a breakpoint (inside `App::request_to_server` holding `self.skin.borrow_mut()`, or `App::tick_server` holding `self.skin.borrow()`), `vba_pump()` pumps window messages (`shell::pump_window_messages()`). If Classic's page sends `Operation::RunMacro`, `App::request_in_vba_break` (`:539`) opens a modal `dialogs::message(...)` (`MessageBoxW` / `gtk::MessageDialog::run()`) **without setting `ASKING` or `HOLDING`**. Inside that modal dialog's OS message pump, subsequent `WebMessageReceived` callbacks re-enter `App::request` → `request_in_vba_break` recursively (stacking unbounded modal message boxes), and on GTK/wry (`window/messages.rs:44-47`), `pump_window_messages` runs `system::turn(false)` which can dispatch timer/IPC callbacks while `self.skin` is mutably borrowed! *(Note: `OwnedSession::debug_idle` at `calcvba-host/src/debug.rs:368-371` IS properly guarded against `RefCell` `BorrowMutError` on `AgentHost(Rc<RefCell<Session>>)` via `self.executing.try_borrow_mut()`, returning `Err(Reentry)` before invoking `(hooks.idle)`.)*
  4. **Non-RAII `in_break` flag (`dna-calc-desktop/src/vba_debug.rs:144-146`):**
     ```rust
     let outer = flag.replace(true);
     pump(stopped);
     flag.set(outer);
     ```
     No `Drop` guard restores `flag` (`in_break`). If `pump(stopped)` panics and is caught, `in_break` stays `true` permanently, causing `App::request` to reject/hold all subsequent workbook commands forever.
- **Code Reference:**
  - `CalcVBA/crates/calcvba-debug-agent/src/transport.rs:200-208` (`Serving::stop`), `244-280` (`Listener::accept_with`), `303-333` (`Listener::serve_stoppable`)
  - `DnaCalc/apps/dna-calc-desktop/src/vba_debug.rs:138-149` (`VbaDebugging::start` pump closure)
  - `DnaCalc/apps/dna-calc-desktop/src/app.rs:281-288` (`vba_pump`), `524-551` (`request_in_vba_break`), `556-596` (`sync_vba_debugging`), `731-739` (`tick`)
- **Minimal Fix:**
  1. In `calcvba-debug-agent/src/transport.rs`: set `stream.set_write_timeout(Some(self.handshake))` alongside `set_read_timeout`, and handle per-connection I/O errors inside `accept_with` by `continue`ing the loop (only returning `Err` when `self.stopped.load(Ordering::Acquire)` is true or `self.listener.accept()` fails fatally). In `Serving::stop`, drop/shutdown without blocking the UI thread indefinitely (e.g., detach after a short timeout or use non-blocking accept / poll).
  2. In `dna-calc-desktop/src/vba_debug.rs:144-146`, guard `flag` (`in_break`) with a RAII `Drop` guard.
  3. In `dna-calc-desktop/src/app.rs:538-546`, guard `dialogs::message` with RAII `ASKING`/`HOLDING` flags (and skip opening a second break-mode box if `ASKING.get()` is already true).

---

### 7. [MEDIUM] Uncaught VBA Execution in `Board::drop` Inside Win32 `WM_NCDESTROY`, Multi-Pane Shaper Clobber & Unbounded `Letters` Font Duplication (`DnaCalc/crates/calc-form-pane/src/window.rs:184-191, 337, 495-501`, `DnaCalc/crates/calc-form-pane/src/letters.rs:36-39`, `DnaCalc/apps/dna-forms/src/runtime.rs:51-66, 98-109, 231-236`)

- **Failure Mechanism:**
  Three cross-crate defects span `calc-form-pane` (ActiveX control hosted inside Excel) and `dna-forms`:
  1. **VBA execution inside `Drop` + outside `catch_unwind` in `WM_NCDESTROY`:**
     `dna_forms::runtime::Board::drop` (`DnaCalc/apps/dna-forms/src/runtime.rs:231-236`) unconditionally calls `let _ = self.runtime.call("Forget", &[whole(self.id)]);` and `self.runtime.current.set(-1);` without checking `std::thread::panicking()`.
     - In `DnaCalc/crates/calc-form-pane/src/window.rs:495-501`, `WM_NCDESTROY` executes `let pane = unsafe { Rc::from_raw(own) };` **outside** the `catch_unwind` at line 506! When the window held the last strong reference to `Pane`, `pane` drops `Open { board: Board }` inside `WM_NCDESTROY`, executing CalcVBA bytecode (`Host.Forget`) across the Win32 `extern "system" fn procedure` boundary with no unwind protection (any panic aborts the host Excel process; and if dropped during a panic unwind, triggers double-panic abort).
     - Furthermore, if a `Board` is dropped while another `Runtime::call` is active on the stack, `self.runtime.call("Forget", ...)` silently fails with `Err(Reentry)` (leaking the form state in `Host.bas` forever) while `self.runtime.current.set(-1)` clobbers the active call's `current` board ID.
  2. **Multi-pane `TextShaper` mismatch:**
     Each `Pane::new` allocates its own `letters: Letters` (`window.rs:101`). On first `Pane::show` (`window.rs:185`), it calls `dna_forms::runtime::use_shaper(Arc::new(self.letters.clone()))` and then `Board::open(...)`. However, `dna_forms::runtime::RUNTIME` (`runtime.rs:52, 98-108`) is a thread-local singleton that captures `shaper()` **once** when first initialized. When a second task pane is created on the same Excel thread, `use_shaper` updates `SHAPER` (used by `text_size`) but **never** updates `RUNTIME.surface`. Pane 2's VBA layout measures text with Pane 1's `Letters` (pinning Pane 1's font cache forever), while Pane 2's `draw()` (`window.rs:337`) builds its `FontTable` from Pane 2's separate `Letters` instance (re-reading TTF files from disk).
  3. **Unbounded `FontArc` file duplication in `calc-form-pane::letters::Letters`:**
     `Letters::face` (`letters.rs:36-39`) caches `Option<FontArc>` (~800 KB for `tahoma.ttf`) keyed by raw `FontId(u64)` with no cap and no deduplication by TTF file path (`tahoma.ttf` vs `tahomabd.ttf` vs `segoeui*.ttf`). Every distinct `FontId` re-reads and stores another full copy of `tahoma.ttf` in RAM permanently.
- **Code Reference:**
  - `DnaCalc/crates/calc-form-pane/src/window.rs:95-109, 184-191, 337, 484-508`
  - `DnaCalc/crates/calc-form-pane/src/letters.rs:10-50`
  - `DnaCalc/apps/dna-forms/src/runtime.rs:51-66, 98-109, 231-236`
- **Minimal Fix:**
  1. Wrap the entire `calc-form-pane/src/window.rs::procedure` (including `WM_NCCREATE` and `WM_NCDESTROY`) in `catch_unwind`. In `Board::drop` (`dna-forms/src/runtime.rs:231-236`), return early if `std::thread::panicking()`, only reset `current` if `self.runtime.current.get() == self.id`, and defer/queue failed `Forget` calls if `Reentry` occurs.
  2. Share a single `Letters` instance (e.g., via `OnceLock<Letters>`) across all `Pane`s in `calc-form-pane`, and deduplicate loaded `FontArc`s by font filename (`"tahoma.ttf"`, `"tahomabd.ttf"`, `"segoeui*.ttf"`) rather than by raw `FontId(u64)`.

---

### 8. [MEDIUM] Cross-Workbook `SURFACE`/`DRAWN`/`PICTURES`/`FACES` Sharing & `dnacalc serve` Non-Parkable Modal-Form Blocking of HTTP Agent Threads (`DnaCalc/crates/calc-vba/src/calcforms.rs:50-64, 553-574, 704-756`, `DnaCalc/apps/dna-forms/src/runtime.rs:459-468, 1040-1045`, `DnaCalc/apps/dnacalc/src/serve/userforms.rs:60-73`, `DnaCalc/apps/dnacalc/src/serve/agent.rs:17-25`)

- **Failure Mechanism:**
  1. **Cross-workbook & UI/macro state entanglement:**
     - `DnaCalc/crates/calc-vba/src/calcforms.rs:53-55` shares a single thread-local `SURFACE: RefCell<Option<Arc<SurfaceFactory>>>` and `DRAWN: Cell<bool>` across all workbooks, all UserForms, and all worksheet ActiveX controls on the thread. `draw_sheet()` (`calcforms.rs:728`) unconditionally resets `DRAWN.set(false)` globally, which can suppress a UserForm's pending `Pump.Changed` redraw if a sheet ActiveX repaint interleaves during a modeless/nested form turn.
     - Both `calcforms.rs:554, 720` and `dna-forms/src/runtime.rs:1040, 1045` call `SurfaceFactory::snapshot()` on every single frame/sheet repaint, directly exposing `DnaCalc`'s production UI hot paths to Pass 2 P2-14's unbounded `SurfaceState.calls` / `text_runs` leak and $O(T^2)$ snapshot cloning amplification.
     - `dna-forms/src/runtime.rs:463-467` (`Board::kept`) stores DNA Calc's own UI SVG icons via `Picture::keep_svg` into the same process-global `calcforms_pal::picture::PICTURES` static map that untrusted workbook VBA accesses via `CreateObject("CalcForms.Surface").KeepPicture` / `Prim::DrawImage`, and does not validate that the parsed `width`/`height` attributes are finite and `> 0.0` (if `0.0` or `NaN` enters `Picture::keep_svg`, `calc-form-drawing/src/lib.rs:186` computes `src.x / w` = `NaN`/`Inf`, which `serde_json` silently serializes as `null`).
  2. **`dnacalc serve` HTTP agent deadlock/starvation during non-parkable modal UserForms:**
     In `DnaCalc/apps/dnacalc/src/serve/userforms.rs:60-82`, `SocketLink` sets `can_wait() -> true` and `prefers_pause() -> true`. Whenever a modal `UserForm.Show` runs in a VBA context that CalcVBA cannot park (e.g., inside `Class_Terminate`, a worksheet function, a default member, or a cross-project call), `calc-vba/src/calcforms.rs:537` falls back to `view.next_input()` → `SocketLink::wait()` (`userforms.rs:60-73`), which blocks the single `dnacalc-runtime` owner thread indefinitely in `self.inputs.channel.recv_timeout(250ms)`. Meanwhile, `apps/dnacalc/src/serve/agent.rs:18-20` sends `ToOwner::Agent(..., send)` to `to_owner` and blocks the HTTP connection thread in **`answer.recv()` with no timeout**, starving all MCP agent doors and all other WebSocket browser sessions until the modal form closes (or the page disconnects).
- **Code Reference:**
  - `DnaCalc/crates/calc-vba/src/calcforms.rs:50-64, 553-574, 704-756`
  - `DnaCalc/apps/dna-forms/src/runtime.rs:459-468, 1040-1046`
  - `DnaCalc/crates/calc-form-drawing/src/lib.rs:182-188`
  - `DnaCalc/apps/dnacalc/src/serve/userforms.rs:60-82`
  - `DnaCalc/apps/dnacalc/src/serve/agent.rs:14-26`
- **Minimal Fix:**
  1. Switch `calcforms.rs` and `dna-forms/src/runtime.rs` to a lightweight `SurfaceFactory::scene_snapshot()` that clones only the `Scene` (not `calls` history); scope `SurfaceFactory` / `PictureStore` / `FontFace` tables per workbook/UI session rather than process-global statics; validate `width > 0.0 && height > 0.0 && is_finite()` in `Board::kept` (`dna-forms/src/runtime.rs:463-467`) and guard `w > 0.0 && h > 0.0` in `calc-form-drawing/src/lib.rs:185`.
  2. In `apps/dnacalc/src/serve/agent.rs:20`, use `answer.recv_timeout(...)` returning `Posted::Later { seconds }` (or HTTP 503) when `dnacalc-runtime` is blocked in a synchronous modal form/macro rather than blocking HTTP threads indefinitely.

---

### 9. [LOW] `calcforms-pal-web::CanvasShaper` `Send + Sync` Auto-Trait vs `thread_local! RefCell` Runtime Panic & Clobber (Soundness Clarification) (`CalcForms/crates/calcforms-pal-web/src/lib.rs:12-64`)

- **Failure Mechanism:**
  Verification of Pass 2 P2-15 Assumption #7 confirms the exact risk boundary:
  - `CanvasShaper(())` (`CalcForms/crates/calcforms-pal-web/src/lib.rs:19`) is a zero-sized unit wrapper, so Rust auto-derives `Send + Sync`, allowing `Arc<CanvasShaper>` to satisfy `SharedShaper = Arc<dyn TextShaper + Send + Sync>`.
  - **Not memory-unsound (no UB):** Because the `!Send`/`!Sync` `web_sys::CanvasRenderingContext2d` is stored inside `thread_local! static CANVAS: RefCell<Option<Canvas>>` (`:12-14`), sending or sharing `Arc<CanvasShaper>` across threads never aliases or races on another thread's `Canvas` — each thread observes its own independent TLS slot (`None`).
  - **Confirmed runtime panic & state clobber:** Calling `CanvasShaper::shape` on any thread other than the creator immediately panics at line 35 (`canvas.as_ref().expect("a canvas before the first text")`); calling `CanvasShaper::new(canvas2)` on the same thread silently overwrites `CANVAS` for all earlier `CanvasShaper` instances (and panics with `BorrowMutError` if invoked re-entrantly during `shape()`).
  - **Desktop / `DnaCalc` impact verified:** `DnaCalc` does **not** depend on `calcforms-pal-web` or `GdiClassicShaper` in `dna-calc-desktop`, `dna-forms`, or `calc-form-pane` (`dna-forms` uses `PageLetters` / `calc-form-pane::letters::Letters`, and `calc-vba` uses `StubShaper` / `PageLetters`). Thus `GdiClassicShaper`'s release-mode `assert_eq!(key.font, self.font_id)` panic (`calcforms-pal-win/src/text.rs:431`) does **not** fire from `DnaCalc` desktop; it fires exclusively from `CalcForms/crates/calcforms-bootstrap/src/bin/calcforms-workbook.rs:36` and `examples/layout_probe.rs:49` (and `AbGlyphShaper`'s `debug_assert_eq!` fires from `calcforms-bootstrap/src/main.rs:406`).
- **Code Reference:**
  - `CalcForms/crates/calcforms-pal-web/src/lib.rs:12-64` (`CANVAS`, `CanvasShaper`)
  - `DnaCalc/crates/calc-form-pane/src/letters.rs:53-59` (`AbGlyphShaper::new(key.font, font)` per call — avoids mismatch)
  - `DnaCalc/crates/calc-vba/src/calcforms.rs:67-78`, `DnaCalc/apps/dna-forms/src/runtime.rs:53, 170` (`PageLetters` / `StubShaper`)
  - `CalcForms/crates/calcforms-bootstrap/src/bin/calcforms-workbook.rs:36`, `src/main.rs:406` (`load_desktop_text(FontId(1), ...)` / `AbGlyphShaper::new(FONT_ID, ...)`)
- **Minimal Fix:**
  Replace `.expect("a canvas before the first text")` and `.expect("text metrics")` in `calcforms-pal-web/src/lib.rs:35, 47` with graceful fallback to `StubShaper` (using `try_borrow`), and key `CANVAS` in a thread-local `HashMap<u64, Canvas>` by per-instance ID (removing on `Drop`) so multiple canvases on the same thread do not clobber each other.

---

## Pass 2 Cross-Crate Assumption Verification Table

| Source Report & Assumption | Target Seam / Files Verified | Status | Concrete Pass 3 Verification Result |
|---|---|---|---|
| **P2-06 #3:** `calc-vba` `bind_native_dispatch_*` COM refcount ownership on `Err` when `self.com == None` | `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-868` ↔ `CalcVBA/crates/calcvba-hal/src/adapters/standard/com.rs:789-892` ↔ `calcvba-com/src/windows_bridge.rs:552-569` | **VIOLATED (Finding #3, HIGH)** | Contract is contradictory: `engine.rs:802` & `standard/com.rs:815` claim HAL/bridge consumes `dispatch` on success or failure, yet `spreadsheet.rs:846,866` and `standard/com.rs:795-811,871-889` return `Err` without releasing (1-ref leak), and `windows_bridge.rs:564-565` calls `add_ref_dispatch` before fallible `register_app_object_shared` (2-ref leak on `Err`). |
| **P2-06 #4:** `calc-vba` (`projection.rs:244`, `calcforms.rs:373`) `HostObject::new_with_services` identity/lifetime contract | `DnaCalc/crates/calc-vba/src/{projection.rs:238-245, calcforms.rs:369-374}` ↔ `CalcVBA/crates/calcvba-host-api/src/object.rs:181-373, 450-459` | **VERIFIED SOUND** | `identity: *const ()` is strictly compared by pointer equality in `same_identity` (`object.rs:333`) and never dereferenced as a COM vtable; `payload` and `services` both retain `Rc<ModelObject>` / `Rc<HostSide>` across `resolve_interface` views; `UNKNOWN_VTABLE::release` wraps drop in `catch_unwind`. |
| **P2-06 #5:** `calc-vba` (`office.rs`) relies on `calcvba-office::ReadLimits` to bound OVBA RLE bombs & stream sizes | `CalcVBA/crates/calcvba-office/src/storage.rs:11-30, 490-576` ↔ `CalcVBA/crates/calcvba-ovba/src/compress.rs:29-130` | **VERIFIED SOUND** | `calcvba_ovba::compress::decompress` enforces `limit` with `checked_add` *before* every raw chunk copy, literal push, and copy-token expansion; `storage.rs` bounds `project_bytes` (16 MiB), `directory_bytes` (2 MiB), `modules` (1024), `module_bytes` (4 MiB), and cumulative `total_source_bytes` (16 MiB). |
| **P2-06 #6:** `calc-vba-debug` assumes `calcvba-debug-agent` safely handles listen, rendezvous, wake, pump & shutdown | `DnaCalc/crates/calc-vba-debug/src/lib.rs` + `apps/dna-calc-desktop/src/{app.rs, vba_debug.rs}` ↔ `CalcVBA/crates/calcvba-debug-agent/src/{attach.rs, transport.rs, hosted.rs}` | **VIOLATED (Finding #6, HIGH + P2-06 #5 CRIT)** | Confirmed P2-06's `/tmp` symlink/pre-creation hijack & non-CSPRNG token, plus 4 new Pass 3 concurrency/shutdown bugs: transient peer disconnect kills listener thread permanently (`transport.rs:275,318`), `AttachPoint::drop` blocks STA UI thread up to 10 s or forever on stalled `write_message` (`transport.rs:200-208`), `request_in_vba_break` opens modal `MessageBoxW` without `ASKING`/`HOLDING` (`app.rs:539`), and `vba_debug.rs:144-146` lacks RAII `Drop` guard on `in_break`. (`SessionDebugger::idle` vs `AgentHost` `RefCell` is verified safe via `OwnedSession.executing.try_borrow_mut()`.) |
| **P2-06 #10:** `calc-vba` 13 TLS slots + `calcforms.rs` 8 TLS cells re-entrancy (`RefCell` `BorrowMutError` / `dialog::with_events` assert) | `DnaCalc/crates/calc-vba/src/{calcforms.rs, dialog.rs, projection.rs, forms.rs, forms/page.rs, events/source.rs, files.rs, lib.rs}` | **PARTIALLY VIOLATED (Finding #8, MEDIUM)** | All `RefCell` borrows on `WINDOWS`, `PROJECTS`, `SHEETS`, `SESSION_MODELS`, `EVENT_HUBS`, `MessageLink::inputs`, and `PageForms::stash` are dropped *before* invoking external `FormView`/`PageLink`/VBA callbacks (no direct `BorrowMutError` found in `calcforms.rs`). `dialog.rs:199` `assert!(wait::request())` is upheld by `events/source.rs:669` (`!callback_active() \|\| wait::allowed()`). However, shared thread-local `SURFACE`/`DRAWN` suffer cross-workbook/sheet clearing (`calcforms.rs:728`) and $O(T^2)$ `snapshot()` amplification. |
| **P2-14 #1:** `TextShaper` implementations tolerate arbitrary `FontId`, never panic (`GdiClassicShaper::assert_eq!`), and handle `FontEmRounding` | `DnaCalc/crates/calc-form-pane/src/letters.rs:53-59`, `calc-form-drawing/src/lib.rs:275-333`, `CalcForms/crates/calcforms-pal-win/src/text.rs:431`, `calcforms-bootstrap/src/{main.rs, bin/calcforms-workbook.rs}` | **VIOLATED in `CalcForms`, SAFE in `DnaCalc` desktop (Finding #7 & #9)** | `DnaCalc` desktop does **not** use `GdiClassicShaper` (`calc-form-pane/src/letters.rs:56` creates fresh `AbGlyphShaper::new(key.font, font)` per call, avoiding mismatch; `calc-vba`/`dna-forms` use `PageLetters`/`StubShaper`). `GdiClassicShaper`'s release-mode `assert_eq!` fires from `calcforms-bootstrap`'s `calcforms-workbook.rs:36` and `layout_probe.rs:49`. Meanwhile `calc-form-pane::Letters` caches duplicate ~800 KB `FontArc`s per distinct `FontId` without cap (Finding #7). |
| **P2-14 #2:** `Scene` consumers (`calc-form-drawing`, `calc-form-pane`, `dna-forms`) share `SurfaceFactory`/`PICTURES`/`FACES` safely | `DnaCalc/crates/calc-form-drawing/src/{lib.rs, svg.rs}`, `calc-form-pane/src/window.rs`, `apps/dna-forms/src/runtime.rs` | **VIOLATED (Finding #2, #7, #8)** | `calc-form-drawing::steps`/`steps_of`/`svg` call `render_full` and inherit `render_node`'s cycle stack overflow & $2^{40}$ DAG hang; `calc-form-drawing::LetterWidths::read` has a 4.29B-iteration DoS (Finding #2); `dna-forms` mixes UI SVGs with untrusted workbook VBA in process-global `PICTURES` and passes unvalidated `width`/`height` into `Picture::keep_svg` → `NaN`/`Inf` JSON `null` in `calc-form-drawing:186` (Finding #8); `Board::drop` runs VBA inside `WM_NCDESTROY` outside `catch_unwind` (Finding #7). |
| **P2-14 #3a:** `FormSession` assumes `calcvba_hal::wait::request()` does not park synchronously while `Pump`'s `MutexGuard` is held | `CalcForms/crates/calcforms-calcvba-adapter/src/session.rs:151, 205` ↔ `CalcVBA/crates/calcvba-hal/src/wait.rs:150-172, 197-203` | **VERIFIED SOUND** | `wait::request()` (`wait.rs:197-203`) only reads `ALLOWED.get()` and sets `REQUESTED.set(true)` (no stack switch or yield). Actual parking (`(parking.park)()`) occurs in `wait::until_answered` (`wait.rs:163`, called from `calcvba-jit/src/helpers.rs:4620`) *after* `Pump::invoke` / `Pump::ask` returns `Err(...)` and drops `MutexGuard<'_, Waiting>`. |
| **P2-14 #3b & P2-15 #3 & P2-16 #1:** Precompiled `library.image` / `extra.image` / `forms.image` ABI validation & `Mode::WindowsFaithful` wasm32 portability | `CalcVBA/crates/calcvba-host/src/{lib.rs:458-489, image.rs:9-59}`, `calcvba-ir/src/{image.rs, packed.rs}`, `CalcForms/build.rs`, `DnaCalc/apps/dna-forms/build.rs` | **VIOLATED (Finding #4, HIGH)** | `calcvba_ir::packed` is a positional field-less format with only static `START = b"CalcVBA module 1\n"` and `OX_IMAGE_VERSION = 5` (no schema digest/revision check); `load_project_with_compiled_references` never verifies declaration-to-image parity; both `build.rs` files use directory-only `rerun-if-changed`. (`Mode::WindowsFaithful` IS portable to `wasm32`.) |
| **P2-14 #3c:** `OxRuntime::drop` → `release_class_instance` / `drain_object_terminations` under `SessionBackend::JitBusy` & panic unwind | `CalcForms/crates/calcforms-calcvba-adapter/src/runtime.rs:702-714` ↔ `CalcVBA/crates/calcvba-engine/src/default_instances.rs:87-109` ↔ `calcvba-vm3/src/lib.rs:7898-7923` | **CONFIRMED VIOLATED (P2-14 H5 + Finding #7)** | Confirmed: `OxRuntime::drop` runs arbitrary VBA `Class_Terminate` without checking `std::thread::panicking()`, silently skips termination under `SessionBackend::JitBusy` (`default_instances.rs:95, 107`), and discards termination faults. Pass 3 found the parallel defect in `DnaCalc/apps/dna-forms/src/runtime.rs:231-236` (`Board::drop`) running VBA inside `calc-form-pane`'s uncaught `WM_NCDESTROY` (Finding #7). |
| **P2-15 #1:** Module-name hygiene from `calcvba-office` → `calc-vba` → `calc-host-vba` → `CalcForms` | `CalcVBA/crates/calcvba-office/src/lib.rs:556-567` → `DnaCalc/crates/calc-host-vba/src/lib.rs:1195-1234` → `calc-vba/src/calcforms.rs` | **VIOLATED (Finding #5, HIGH)** | Confirmed unbroken VBA source injection chain from `calcvba-office::valid_name` (permits spaces, `'`, `:`, `()`, `.`, etc.) through `calc-host-vba` and `calc-vba/src/calcforms.rs` (`compose`, `declare_members`, `support_modules`, `sheet_controls_module`) into `CalcForms` codegen. |
| **P2-15 #2:** ActiveX control names & `host.anchor_rectangle` finiteness and rollback in `calc-doc` / `calc-host` / `calc-host-vba` | `DnaCalc/crates/calc-doc/src/load/drawing.rs:745-757` → `calc-host/src/shapes.rs:881-916` → `calc-host-vba/src/lib.rs:1010-1019, 1199-1202` | **VIOLATED (Finding #1, HIGH)** | `anchor_rectangle` stays finite (from `i64`/`u32`/`FiniteNumber`), and `SheetControls::members()?` error rollback in `calc-host-vba` is clean. However, unvalidated `u32` `<xdr:row>`/`<xdr:col>` triggers a **4.29B-iteration CPU DoS** in `anchor_rectangle`, and `to < from` produces negative `width`/`height` flowing into `CalcForms`. |
| **P2-15 #7:** `calcforms-pal-web::CanvasShaper` `Send + Sync` vs `!Sync` `thread_local! RefCell<Option<Canvas>>` | `CalcForms/crates/calcforms-pal-web/src/lib.rs:12-64` | **SAFE-RUST PANIC / NOT UB (Finding #9, LOW)** | No UB / no data race because `CANVAS` is `thread_local!`; cross-thread `shape()` panics at line 35 (`expect`), second `new()` clobbers earlier shapers, and re-entrant `new()` panics with `BorrowMutError`. |
| **P2-16 #3:** `dnacalc serve` concurrency/deadlock across socket threads (`PageLetters::tell`, `forms`, `to_owner`), `serve/agent.rs`, and `BrowserForms` | `DnaCalc/apps/dnacalc/src/{serve.rs:1175-1220, serve/userforms.rs:10-83, serve/agent.rs:12-27}` | **VIOLATED (Finding #2 HIGH & #8 MEDIUM)** | No lock-ordering cycle between `policy.owner` / `policy.forms` / `PAGE_LETTERS` (each lock is released before channel sends). However, `PageLetters::tell` on socket threads exposes the 4.29B-iteration DoS and cross-connection font overwrite (Finding #2), and a non-parkable modal UserForm blocks `dnacalc-runtime` in `SocketLink::wait` while `serve/agent.rs:20` blocks HTTP threads indefinitely in `answer.recv()` without a timeout (Finding #8). |
