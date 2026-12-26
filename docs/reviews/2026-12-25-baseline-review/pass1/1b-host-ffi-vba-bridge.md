# Pass 1 Cartography: Host, Object Model, FFI, XLL, COM, JS, Surrogate & VBA Bridge Layer

**Scope:** 22 crates in `DnaCalc` (~191,100 source LOC across 340 files).  
**Method:** Static read-only architectural, trust-boundary, `unsafe`/ABI, concurrency, lifecycle, wire-parsing, and panic-path cartography. Every file path and line number below was verified directly against the repository.

---

## 1. Crate Inventory, Portability & Risk Matrix

| Crate | Files | Src LOC | Portability | `CONTRACT` | `unsafe` | `extern` | `catch_unwind` | `Drop` | IntMut | Role & Layering Notes |
|---|---:|---:|---|:---:|---:|---:|---:|---:|---:|---|
| `crates/calc-host` | 179 | 118,227 | `portable` | YES | 2 | 0 | 0 | 18 | 186 | Authoritative workbook state, `HostSession`, `HostRuntime`, `WorkbookAutomation`; forbids `calc-skin*` and all apps |
| `crates/calc-session-types` | 10 | 1,862 | `portable` | no | 0 | 0 | 0 | 0 | 0 | Neutral grid/print/target/history wire types shared by sessions and views |
| `crates/calc-object-model` | 16 | 5,369 | `portable` | no | 0 | 0 | 0 | 0 | 15 | Single Excel/Office descriptor JSON, `AutoValue`, `ObjectRef`, `ObjectModel` dispatch, `ValuesOnly` profile |
| `crates/calc-com-host` | 24 | 11,548 | `native-only` | no | 707 | 89 | 8 | 21 | 111 | Windows COM projection (generated vtables, `IDispatch`, events, Office/Ribbon/VSTO, RTD, in-proc factory) + Linux SysV x86_64 binary COM (`sysv.rs`) |
| `crates/calc-addin-host` | 5 | 1,673 | `native-only` | no | 1 | 0 | 0 | 1 | 0 | Desktop unified add-in host (`AddinHost`): XLL, COM, VBA, JS + Linux Windows-Excel-DNA PE/LZMA unpacker; forbids `calc-host`/`calc-engine`/`calc-doc` |
| `crates/calc-xll-abi` | 2 | 618 | `native-only` | no | 35 | 1 | 0 | 0 | 0 | Native `XLOPER12`/`FP12`/`XLMREF12` layouts, `Arena`, recursive `from_oper` |
| `crates/calc-xll-values` | 9 | 1,215 | `portable` | no | 0 | 0 | 0 | 0 | 0 | Layout-free Excel C API constants, type strings, value conversions shared by native & wasm XLL hosts |
| `crates/calc-xll-page` | 6 | 1,828 | `portable` | no | 0 | 0 | 0 | 1 | 10 | Wasm C-API add-in host protocol (`guest.js` + binary wire) over `AddinLink`; forbids `calc-xll-abi`/`calc-xll-host`/`calc-js-host` |
| `crates/calc-xll-host` | 15 | 9,567 | `native-only` | no | 336 | 44 | 2 | 9 | 69 | Native XLL loader (`LoadLibraryExW`/`dlopen`), `libffi` invocation, `MdCallBack12`, async/worker pool, C-ABI RTD |
| `platform/calc-xll-shim` | 3 | 144 | `native-only` | no | 18 | 6 | 0 | 0 | 2 | Companion `XLCALL32.DLL` (`cdylib`), C variadic `Excel12` (`variadic.c`) forwarding to `Excel12v` |
| `crates/calc-xll-fixture` | 7 | 3,283 | `native-only` | no | 586 | 129 | 0 | 0 | 47 | Test fixture Rust XLL (`cdylib`, Windows) exercising ABI/async/uncalced/volatility/edges |
| `crates/calc-xll-demo` | 1 | 435 | `native-only` | no | 57 | 10 | 0 | 0 | 6 | Shipped demo XLL (`cdylib`, Windows & Unix) for Formula Explorer Cabinet/Stage |
| `crates/calc-ffi-functions` | 4 | 1,419 | `portable`\* | no | 86 | 17 | 3 | 0 | 4 | `dnacalc_functions` C library (`cdylib`/`rlib`): `Engine`, `dna_call`, UTF-16 helpers, wasm `page.rs` allocator (`unix` uses `libc::localtime_r`) |
| `crates/calc-ffi-formulas` | 2 | 782 | `portable` | no | 65 | 21 | 0\*\* | 0 | 6 | `dnacalc_formulas` C library (`cdylib`/`rlib`): level-0 `Formula` sessions over `calc-formula-host` |
| `crates/calc-hosting-ffi` | 3 | 1,251 | `portable`† | no | 80 | 26 | 0\*\* | 0 | 12 | `dnacalc` C library (`cdylib`): workbooks, object model, + Windows in-proc COM `DnaCalc.Application` (`com.rs`) |
| `crates/calc-js-host` | 11 | 3,804 | `portable` | YES | 10‡ | 5 | 0 | 6 | 34 | Office.js custom functions adapter: QuickJS (default), V8 (`engine-v8`), Boa (`engine-boa`), Browser Worker (`engine-browser`) |
| `crates/calc-office-js` | 8 | 2,207 | `portable` | no | 0 | 0 | 0 | 1 | 8 | Office.js `context.sync()` batch JSON wire protocol, `Executor<M: ObjectModel>`, XML/JSON manifest loader; forbids all apps |
| `crates/calc-macro-security` | 1 | 486 | `portable` | no | 0 | 0 | 0 | 0 | 0 | `MacroSecurity` (`Off`/`Guarded`/`Unguarded`), `MacroPolicy`, CLI/env pinning, MOTW `FileOrigin` |
| `crates/calc-surrogate-wire` | 1 | 895 | `portable` | no | 0 | 0 | 0 | 0 | 0 | Zero-dep binary IPC envelope (`DNSG` magic, incarnation nonce, sequence, request/parent framing) |
| `crates/calc-vba` | 33 | 19,965 | `portable` | no | 7 | 0 | 0 | 6 | 87 | Portable VBA adapter over CalcVBA (`calcvba-*`) & CalcForms: UDFs, events, object-model projection, `virtual_fs`, OVBA reader |
| `crates/calc-vba-debug` | 1 | 122 | `native-only` | no | 0 | 0 | 0 | 0 | 0 | Native wrapper around `calcvba-debug-agent::SessionDebugger` (loopback TCP + `<temp>/calcvba-debug/<pid>.json` rendezvous) |
| `crates/calc-host-vba` | 10 | 6,011 | `portable` | no | 0 | 0 | 0 | 3 | 26 | Composition of `calc-host` + `calc-vba`: `WorkbookEvents`, `ProjectGrant` trust gate, `.xlam` add-ins, RibbonX, macro files |

> **Notes:**
> - `*` `calc-ffi-functions` declares `portability = "portable"` with target-gated `libc` (`#[cfg(unix)]`), `kernel32` (`#[cfg(windows)]`), and `page.rs` (`#[cfg(target_arch = "wasm32")]`).
> - `**` `calc-ffi-formulas` and `calc-hosting-ffi` delegate most C entrypoints through `dnacalc_functions::on()` (`calc-ffi-functions/src/lib.rs:294`), which wraps `catch_unwind`; however, several standalone exports bypass `on()` (detailed in §3.1).
> - `†` **Portability invariant violation candidate:** `calc-hosting-ffi` declares `portability = "portable"` in `DnaCalc/crates/calc-hosting-ffi/Cargo.toml:10`, yet calls ungated `std::fs::read` (`DnaCalc/crates/calc-hosting-ffi/src/lib.rs:455`) and `std::fs::write` (`DnaCalc/crates/calc-hosting-ffi/src/lib.rs:502`) outside `#[cfg(not(target_arch = "wasm32"))]`.
> - `‡` The 11th grep match for `unsafe` in `calc-js-host` is `'unsafe-eval'` in a doc comment (`browser_engine.rs:91`); all 10 real `unsafe` occurrences are in `v8_engine.rs`.

---

## 2. Dependency DAG & Trust Boundaries

### 2.1 Layering & Dependency DAG

```mermaid
flowchart TD
    subgraph Foundation["Portable Core & Security Contracts"]
        MS["calc-macro-security"]
        ST["calc-session-types"]
        OM["calc-object-model"]
        XV["calc-xll-values"]
        SW["calc-surrogate-wire"]
    end

    subgraph WorkbookLayer["Workbook Host & VBA Composition"]
        CH["calc-host\n(HostState / HostSession / HostRuntime /\nWorkbookAutomation)"]
        CV["calc-vba\n(CalcVBA + CalcForms + VirtualFS)"]
        CHV["calc-host-vba\n(WorkbookEvents + ProjectGrant)"]
        CVD["calc-vba-debug\n(native-only DAP agent)"]
    end

    subgraph AddinHosts["Add-in & Scripting Hosts (Below OneCalc Ceiling)"]
        XA["calc-xll-abi (native)"]
        XH["calc-xll-host (native)"]
        XS["platform/calc-xll-shim (XLCALL32.DLL)"]
        XP["calc-xll-page (wasm)"]
        COM["calc-com-host (Windows + Linux SysV)"]
        JSH["calc-js-host (QuickJS / V8 / Boa / Browser)"]
        OJS["calc-office-js (batch exec + manifests)"]
        AH["calc-addin-host (native unified set)"]
    end

    subgraph CFaces["C / COM External Library Faces"]
        FF1["calc-ffi-functions\n(dnacalc_functions)"]
        FF2["calc-ffi-formulas\n(dnacalc_formulas)"]
        FF3["calc-hosting-ffi\n(dnacalc + DnaCalc.Application)"]
    end

    MS --> OM
    ST --> CH
    OM --> CH
    OM --> CV
    OM --> COM
    OM --> OJS
    CH --> CHV
    CV --> CHV
    MS --> CHV
    CV --> CVD

    XV --> XA
    XV --> XP
    XA --> XH
    XA --> XS
    XH --> COM
    XH --> AH
    COM --> AH
    CV --> AH
    JSH --> AH
    MS --> AH

    FF1 --> FF2
    FF1 --> FF3
    FF2 --> FF3
    CH --> FF3
    CHV --> FF3
    COM -. "cfg(windows)" .-> FF3
```

Key enforced ceilings (`DnaCalc/tools/xtask/architecture.json`):
- `calc-surrogate-wire` (`lines 551-570`): zero product dependencies; moves bytes only.
- `calc-addin-host` (`lines 597-606`): forbids `calc-host`, `calc-engine`, `calc-doc`, `dna-onecalc` so both OneCalc and DNA Calc share it.
- `calc-js-host` (`lines 572-582`) and `calc-xll-page` (`lines 584-595`): forbid `calc-host`, `calc-engine`, `calc-doc`.
- `calc-office-js` (`lines 4-9`): generic over `ObjectModel`; forbids apps.
- `calc-host` (`lines 11-18, 346-351`): forbids `calc-skin`, `calc-skin-host`, and all apps.

### 2.2 Trust Boundaries

1. **TB-1: Untrusted / Third-Party Native XLLs & Companion Shim (`calc-xll-host`, `calc-xll-abi`, `platform/calc-xll-shim`, `calc-addin-host/src/windows_addin.rs`)**
   - In-process native DLLs/SOs loaded via `LoadLibraryExW` / `dlopen` (`RTLD_LOCAL`). Cannot be memory-sandboxed in-process (the process boundary is the surrogate in `calc-surrogate-wire`), **but** host-side pointer validation, unwind containment, module-unload lifetimes (`async_issued`), worker-thread isolation, PE/LZMA unpacking (`windows_addin.rs`), and `xlFree`/`xlAutoFree12` ownership rules are critical memory-safety boundaries.
2. **TB-2: External & In-Process COM Callers (`calc-com-host`, `calc-hosting-ffi/src/com.rs`)**
   - Arbitrary C/C++/VBA/VBScript/.NET/PowerShell/Python callers invoking generated COM vtables, `IDispatch::GetIDsOfNames`/`Invoke`, `IConnectionPoint`, `IExternalConnection`, `IClassFactory`, and Linux SysV x86_64 raw pointers (`sysv.rs`). Must validate null pointers, `DISPPARAMS`/`SAFEARRAY`/`VARIANT` shapes, STA thread affinity (`RPC_E_WRONG_THREAD`), cross-thread `Release`, and never unwind across ABI.
3. **TB-3: C Library Callers (`calc-ffi-functions`, `calc-ffi-formulas`, `calc-hosting-ffi`)**
   - External C/Python/.NET/VBA callers passing raw pointers (`*mut Engine`, `*mut Book`, `*const Value`, `*const u16`, callback `Reader`), versioned `Settings` structs, and UTF-16 buffers. Thread affinity is enforced on `Engine::thread`, and panics must not escape `extern "system"` / `extern "C"`.
4. **TB-4: Untrusted JS Custom Functions & Office.js Add-in Pages (`calc-js-host`, `calc-office-js`, `calc-addin-host/src/js.rs`)**
   - Sandboxed JS code runs under `ExecLimits` (wall deadline + heap budget). QuickJS enforces interpreter interrupts + heap cap; V8 adds a watchdog thread + custom `ArrayBuffer` `Budget` allocator + near-heap-limit termination; Boa lacks heap/wall limits and is gated to `Unguarded` only (`calc-addin-host/src/js.rs:18-28`); BrowserWorker isolates add-ins in a sub-Worker (`Atomics.wait` + `terminate()`), though CSP (`serve_from`) is required to block dynamic `import()`. `calc-office-js` accepts untrusted JSON batches (`Op` sequences with client-chosen handle IDs) and XML/JSON manifests.
5. **TB-5: Surrogate IPC Process Boundary (`calc-surrogate-wire`)**
   - Framing between the trusted controller (UI/window) and an untrusted/crashable surrogate process running native add-ins. Security depends on strict header validation (`MAGIC`, `VERSION`, `Flow`, reserved bytes, `limit` before payload buffering), 128-bit `Incarnation` nonce rejection without altering sequence state, strict monotonic `sequence`, and callback `parent` validation.
6. **TB-6: Macro Security Gate & VBA Trust Model (`calc-macro-security`, `calc-host-vba/src/trust.rs`, `calc-host/src/automation.rs`, `calc-vba/src/virtual_fs.rs`, `calc-vba/src/office.rs`)**
   - Controls whether workbook/add-in macros run (`Off` / `Guarded` / `Unguarded`), enforces MOTW (`ZoneId` 3/4) and `Network`/`Unknown` blocks via `ProjectGrant`, enforces `Guarded` OS-service denials in `calc-vba`, and parses untrusted `vbaProject.bin` CFB/OVBA streams and virtual-FS paths.
   - **Notable boundary mismatch to audit:** In `DnaCalc/crates/calc-hosting-ffi/src/com.rs:138-153`, `DnaCalc.Application` grants opened workbooks `MacroSecurity::Guarded` for VBA (`ProjectGrant::trust_all("dnacalc.dll", policy)`), while simultaneously wiring raw `std::fs::read`/`std::fs::write` loaders/savers (`lines 144-145`) and giving `ProgramAutomation` `Grant::new(MacroSecurity::Unguarded, FileOrigin::Local)` (`line 152`).
7. **TB-7: VBA Debugger IPC Boundary (`calc-vba-debug`)**
   - Opens a local loopback TCP listener (`calcvba-debug-agent::SessionDebugger`) and writes a token-bearing rendezvous JSON to `<temp>/calcvba-debug/<pid>.json` (`DnaCalc/crates/calc-vba-debug/src/lib.rs:5-8, 91-103`). Allows live code edits (`on_edit`) and Immediate/Watch evaluation on the owner thread; temp-dir permissions and token handling warrant verification alongside CalcVBA.

---

## 3. High-Risk Zones (Exact Locations)

### 3.1 `unsafe` Clusters & Unwind Boundaries (`catch_unwind` Audit)

#### A. COM Projection (`calc-com-host` — 707 `unsafe`, 89 `extern`, 8 `catch_unwind`)
- **Generated Vtables & Refcounting (`DnaCalc/crates/calc-com-host/src/runtime.rs:77-437`):**
  - Raw `#[repr(C)] Wrapper` with embedded `TearOff` pointers (`support`, `container`, `connection`) initialized via self-referential raw pointer (`lines 146-149`).
  - `abi()` (`line 37-39`) wraps `catch_unwind` -> `E_UNEXPECTED`, used by `query` (`208`), `type_count` (`262`), `type_info` (`288`), `supports` (`327`), `find_point` (`362`), and `dispatch::{names, invoke}` (`dispatch.rs:58, 126`).
  - **Missing `catch_unwind` / unchecked `this`:** `add_ref` (`216-218`), `release` (`219-246`, only wraps `destroy` and `tell_if_unused` in `catch_unwind`, dereferences `&*this` unconditionally and uses `fetch_sub(1) - 1` which panics on underflow in debug / wraps in release), `tear_query`/`tear_add`/`tear_release` (`313-325`), `enum_points` (`350-356`), `add_connection`/`release_connection` (`399-417`).
  - **Build-generated vtables:** `DnaCalc/crates/calc-com-host/build.rs:1-8` + `generate.rs` emits `OUT_DIR/vtables.rs` (`runtime.rs:98`). Any mismatch between descriptor JSON and generated `extern "system"` thunk signatures is silent ABI corruption.
- **Linux SysV x86_64 Binary COM (`DnaCalc/crates/calc-com-host/src/sysv.rs` — 276 `unsafe`, 64 `extern "C"`, only 2 `catch_unwind`!):**
  - Hand-rolled `VARIANT`, `SAFEARRAY`, `BSTR` (`sys_alloc_string_len:276`, `sys_free_string:299`, `sys_string_len:311`, `sys_safe_array_destroy:181`), `IClassFactory`, `IDispatch`, `IConnectionPointContainer`, `IConnectionPoint` using raw `std::alloc::{alloc, dealloc}` (`lines 160-161, 191-192, 278, 305`).
  - **Critical unwind gaps:** Only `abi()` (`line 401`) and `invoke` (`line 869`) use `catch_unwind`. `sys_alloc_string_len` (`line 278`) and `sys_free_string` (`line 305`) call `Layout::from_size_align(...).expect("bstr layout")` inside `pub unsafe extern "C" fn` **without `catch_unwind`**; `sa_layout`/`sa_data_layout` (`lines 149, 152`) also `.expect(...)` inside `sys_safe_array_destroy` (`line 181`). `factory_*` (`509-557`), `container_*` (`1204-1219`), and `point_*` (`1250-1343`) need full unwind & null-`this` verification.
- **In-Process COM DLL Server (`DnaCalc/crates/calc-com-host/src/in_process.rs` & `DnaCalc/crates/calc-hosting-ffi/src/com.rs`):**
  - `Factory_Impl::CreateInstance` (`in_process.rs:76`) wraps `catch_unwind`.
  - **Missing `catch_unwind` at DLL exports:** `DllGetClassObject` (`com.rs:162` -> `in_process.rs:93`), `DllCanUnloadNow` (`com.rs:167`), `DllRegisterServer` (`com.rs:172` -> `in_process.rs:140`, which has `.expect("it is in a folder")` at `in_process.rs:142`!), and `DllUnregisterServer` (`com.rs:177` -> `in_process.rs:150`).
- **COM Office / Add-in / Ribbon / VSTO / RTD (`DnaCalc/crates/calc-com-host/src/office.rs` [53 `unsafe`], `rtd_native.rs` [45 `unsafe`], `values.rs` [31 `unsafe`], `automation.rs` [14 `unsafe`], `office/vsto.rs` [9 `unsafe`]):**
  - Raw `SAFEARRAY`/`VARIANT`/`BSTR` lifetime ownership (`values.rs:113-139`, `ArrayOwner` Drop at `values.rs:376`), foreign COM add-in `QueryInterface`/`OnConnection`/`GetCustomUI` vtable calls, `CoRegisterClassObject`/`RegisterActiveObject`/`CoRegisterMessageFilter` (`automation.rs`).

#### B. Native XLL Host, ABI & Companion Shim (`calc-xll-host` [336 `unsafe`], `calc-xll-abi` [35 `unsafe`], `calc-xll-shim` [18 `unsafe`])
- **Callback Dispatcher & Doorbell (`DnaCalc/crates/calc-xll-host/src/callbacks.rs` — 92 `unsafe`):**
  - `dispatch` (`line 306`) and `md_callback12` (`line 386`) wrap `catch_unwind` (`line 312`) and withdraw TLS `FRAME` (`line 324`) to prevent re-entrant `&mut Frame` aliasing.
  - **CRITICAL Unwind/Poison Risk:** `post_macro12` (`callbacks.rs:405-416`) is `pub unsafe extern "C" fn` callable from any add-in background thread — it has **NO `catch_unwind`** and calls `MACRO_POSTS.lock().unwrap().push(...)` (`line 415`), plus has no queue bound (unbounded memory growth if spammed).
  - **Lifetime erasure:** `enter()` (`callbacks.rs:123-126`) casts `&mut Frame<'_>` to `*mut Frame<'static>` stored in TLS `FRAME` (`line 110`).
- **C-ABI RTD Server Callbacks (`DnaCalc/crates/calc-xll-host/src/rtd.rs` — 35 `unsafe`, 17 `extern`, 0 `catch_unwind`):**
  - `collect` (`rtd.rs:1319-1335`) is `unsafe extern "C" fn` passed to native add-ins (`ConnectData`/`RefreshData`) with **NO `catch_unwind`**, dereferencing `context.cast::<Vec<RefreshColumn>>()` without null check.
  - `events_update_notify` / `events_heartbeat_interval` / `events_set_heartbeat_interval` / `events_disconnect` (`rtd.rs:1347-1353`) are leaked `Box::leak` C callbacks (`Arc::into_raw(notices.clone())`) callable from background add-in threads — verify unwind safety and atomic correctness.
- **Dynamic Library Loading & PE Inspection (`DnaCalc/crates/calc-xll-host/src/sys/windows.rs` [71 `unsafe`], `sys/unix.rs` [29 `unsafe`]):**
  - Windows: `LoadLibraryExW`, `GetProcAddress`, `FreeLibrary`, `FindResourceW`/`LockResource`, `DbgHelp::ImageDirectoryEntryToData` (serialized by `DBGHELP: Mutex<()>` at `windows.rs:317`), `EnumWindows`/`EnumChildWindows`/`DestroyWindow` for measured xlOil 0.22.1 teardown (`windows.rs:43-69, 76-83`).
  - Unix: `dlopen(..., RTLD_NOW | RTLD_LOCAL)`, `dlsym`, `dlclose`, `pthread_getattr_np` (`unix.rs:124-138, 168-271`).
  - Function pointer transmutes of `xlAutoOpen`/`xlAutoClose`/`xlAutoRemove`/`xlAutoFree12` (`native.rs:212, 290, 792, 806`) and `DnaCalcBind*` (`unix.rs:224-240`).
- **`libffi` Dynamic Signature Dispatch (`DnaCalc/crates/calc-xll-host/src/invoke.rs` [32 `unsafe`], `call.rs` [43 `unsafe`]):**
  - Constructs `libffi::middle::Cif` from XLL registration type strings and invokes arbitrary native exports (`xlfRegister` and `xlfCall`). Any type-string/ABI mismatch or buffer overread on in-place modified arguments (`C`/`D`/`F`/`G`/`K%`/`Q`/`U`) directly causes memory corruption.
- **Companion Shim (`DnaCalc/platform/calc-xll-shim/src/bridge.rs` [18 `unsafe`] & `variadic.c`):**
  - `variadic.c:6-15`: `__declspec(dllexport) int __cdecl Excel12(int function, void* result, int count, ...)` packs up to 255 `va_arg` pointers on stack and forwards to `__stdcall Excel12v`.
  - `bridge.rs:68-81`: `Excel12v` transmutes `AtomicUsize` `CALLBACK` to `Callback12` (`line 79`); `LPenHelper` (`line 55-63`) writes `(*info).mode = 0`. No `catch_unwind` (though `Excel12v` forwards to `md_callback12` which catches panics).
- **ABI Wire Value Arena (`DnaCalc/crates/calc-xll-abi/src/value.rs` [29 `unsafe`], `lib.rs` [6 `unsafe`]):**
  - `from_oper` (`value.rs:184-190`) traverses untrusted `XLOPER12` pointers with recursion depth and a 1,048,576-cell budget; `snapshot_operand` (`lib.rs:118-120`) uses `read_unaligned`.
- **Fixture & Demo XLLs (`calc-xll-fixture` [586 `unsafe`], `calc-xll-demo` [57 `unsafe`]):**
  - `calc-xll-fixture` is a Windows test fixture; `calc-xll-demo` is a shipped demo XLL using `thread_local!` `UnsafeCell` static return buffers (`calc-xll-demo/src/lib.rs:88-92`).

#### C. C Hosting, Functions & Formulas FFI (`calc-ffi-functions` [86 `unsafe`], `calc-ffi-formulas` [65 `unsafe`], `calc-hosting-ffi` [80 `unsafe`])
- **Central Guard (`DnaCalc/crates/calc-ffi-functions/src/lib.rs:294-317`):** `on()` validates non-null `engine`, verifies `engine.thread == current().id()`, and wraps `catch_unwind`.
- **Direct Findings / Missing Guards (High Priority for Pass 2):**
  1. **Null-pointer dereferences before write in `calc-hosting-ffi/src/lib.rs`:**
     - `dna_workbook_new` (`lib.rs:435-443`): dereferences `*book = ...` (`line 440`) without `book.is_null()` check.
     - `dna_workbook_open` (`lib.rs:447-461`): dereferences `*book = ...` (`line 457`) without `book.is_null()` check.
     - `dna_workbook_open_bytes` (`lib.rs:464-485`): checks `bytes.is_null()`, but NOT `book.is_null()` (`line 477`).
     - `dna_workbook_save_bytes` (`lib.rs:508-521`): dereferences `(*bytes, *length) = ...` (`line 517`) without checking `bytes.is_null()` or `length.is_null()`.
     - `dna_give_file` (`lib.rs:420-432`): no `catch_unwind`, and when `length != 0`, calls `std::slice::from_raw_parts(bytes.cast(), length)` (`line 429`) without checking `bytes.is_null()`.
  2. **Exports bypassing `on()` / `catch_unwind` in `calc-ffi-functions/src/lib.rs`:**
     - `dna_engine_new` (`346`), `dna_processor` (`418`), `dna_last_error` (`428` — calls `engine.error.borrow().as_ptr()` with no thread check, no `catch_unwind`, and returns raw pointer into `RefCell<Vec<u16>>`), `dna_free` (`445`), `dna_copy` (`522` — no null check on `to`/`from` when `size != 0`), `dna_length` (`530` — unbounded scan + `.expect("a text ends")` at `line 536`!), `dna_from_utf8` (`562`), `dna_to_utf8` (`581`).
  3. **Wasm raw allocator (`DnaCalc/crates/calc-ffi-functions/src/page.rs:21-33`):** `dna_memory` (`26`) and `dna_memory_free` (`31`) — `dna_memory_free` has no null check on `at` and `layout()` panics on `size > isize::MAX`.
  4. **Unchecked `(*ptr).engine` read before thread check:** `on_formula` (`calc-ffi-formulas/src/lib.rs:263`), `dna_formula_free` (`309`), `dna_workbook_close` (`calc-hosting-ffi/src/lib.rs:530`).

#### D. V8 ArrayBuffer Allocator & Heap Watchdog (`DnaCalc/crates/calc-js-host/src/v8_engine.rs` — 10 `unsafe`, 5 `extern "C"`, 0 `catch_unwind`)
- `budget_allocate` / `budget_allocate_uninitialized` / `budget_free` / `budget_drop` (`lines 45-79`) and `near_heap_limit` (`lines 101-107`):
  - `reserve()` (`lines 51-68`) uses `fetch_add(len)` then checks `before.saturating_add(len) > budget.limit` and rolls back via `fetch_sub(len)`. Under concurrent V8 background threads, a large `len` that wraps `usize` transiently lowers `budget.used` before rollback.
  - `budget_free` (`line 74`) calls `.expect("layout of an allocated block")` inside `extern "C"` without `catch_unwind`.
  - `near_heap_limit` (`line 102`) dereferences raw `*const HeapWatch` without null check.

#### E. VBA Host Object & Native COM Dispatch Bridges (`DnaCalc/crates/calc-vba` — 7 `unsafe`)
- `DnaCalc/crates/calc-vba/src/projection.rs:244` & `DnaCalc/crates/calc-vba/src/calcforms.rs:373`: `unsafe { HostObject::new_with_services(...) }` passing raw `Rc::as_ptr` identity.
- `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:495-500`: `unsafe { calcvba_host_api::object::invoke_double_slot(...) }` invoking typed `Range` slot via raw pointer.
- `DnaCalc/crates/calc-vba/src/runtime/spreadsheet.rs:835-867`: `unsafe fn bind_native_dispatch_object_variant` and `bind_native_dispatch_value` forwarding raw `*mut c_void` COM `IDispatch` pointers into `calcvba-com`.

#### F. Host CallStack Lifetime Erasure & Process Env Mutation
- `DnaCalc/crates/calc-host/src/runtime/call_stack.rs:40, 54`: The **only** 2 `unsafe` blocks in all 118k LOC of `calc-host`. Uses `std::mem::transmute::<NonNull<dyn EventSession + '_>, NonNull<dyn EventSession>>` backed by `Running` `Drop` guard (`line 28-32`). Note: `Running::drop` calls `self.stack.frames.borrow_mut().truncate(self.depth)` — if a panic occurs while `frames` is borrowed, this double-panics.
- `DnaCalc/crates/calc-addin-host/src/lib.rs:54`: `unsafe { std::env::set_var("EXCELDNA_ASSUME_EXCEL_PROCESS", "1") }` (safe only if caller guarantees single-threaded startup before any thread spawn).

---

### 3.2 Interior Mutability, Thread-Locals & Global Statics

High-density state machines where re-entrancy (`RefCell` double-borrow panics), lock ordering, or thread-local lifetime leaks are primary failure modes:

- **Global Statics / Process-Wide State:**
  - `calc-xll-host`: `ASYNC: OnceLock<Mutex<HashMap<usize, Arc<Completion>>>>` (`callbacks.rs:187`), `NEXT_ASYNC: AtomicUsize` (`callbacks.rs:188`), `MACRO_POSTS: Mutex<Vec<String>>` (`callbacks.rs:396`), `DBGHELP: Mutex<()>` (`sys/windows.rs:317`), `ATTEMPTED: OnceLock<Mutex<...>>` (`sys/windows.rs:448`), `XLOIL_0221_*` atomics (`native.rs:23-25`), `KEPT: Mutex<Vec<&'static str>>` (`region.rs:110`).
  - `platform/calc-xll-shim`: `CALLBACK: AtomicUsize` (`bridge.rs:7`).
  - `calc-com-host`: `EXTERNAL_CONNECTIONS` / `CONNECTIONS_MADE` atomics (`runtime.rs:385-387`), `Apartment::retired: Mutex<Vec<usize>>` (`runtime.rs:46`).
  - `calc-object-model`: `DESCRIPTOR: OnceLock<Descriptor>` with per-interface `Vec<OnceLock<MemberIndex>>` (`descriptor.rs:527, 562`).
  - `calc-host`: `EXPORTER: OnceLock<PageExporter>` (`page_export.rs:34`), `EXPORTER: OnceLock<ChartExporter>` (`chart.rs:42`), `NEXT: AtomicU64` (`state.rs:338`), `COUNT: AtomicU64` (`sheet_protection.rs:318`).
  - `calc-js-host`: `v8_engine::ONCE` (`v8_engine.rs:31`), `BUDGET_VTABLE` (`v8_engine.rs:80`).
  - `calc-vba`: `NEXT_MODEL_ID: AtomicU64` (`projection.rs:71`), `NEXT: AtomicU64` (`events/source.rs:1630`).

- **Thread-Locals & Scoped-TLS (Re-entrancy & Cleanup Risks):**
  - `calc-xll-host/src/callbacks.rs:110`: `FRAME: Cell<*mut Frame<'static>>` (raw pointer lifetime-erased!).
  - `calc-com-host/src/in_process.rs:38`: `APPLICATIONS: ManuallyDrop<RefCell<Vec<Rc<Projection>>>>` (deliberately leaked at thread exit!).
  - `calc-com-host/src/typeinfo.rs:20`: `TYPES: RefCell<Option<Result<Types, AutoError>>>`.
  - `calc-host/src/automation/books.rs:826`: `DEFAULT_RUNTIME: ManuallyDrop<Rc<HostRuntime>>` + `OPENING: RefCell<Option<Weak<HostRuntime>>>` (`line 829`).
  - `calc-host/src/automation/information/snapshot.rs:32`: `BUILT: RefCell<Option<(Weak<Snapshot>, HostState)>>`.
  - `calc-host/src/automation.rs:251-253`, `print.rs:31`, `formatting.rs:28`: `scoped_thread_local!` for `SHAPE_CALLER`, `VALUE_OBSERVATION`, `PRINT_OUTPUT`, `AUTOFIT_MEASUREMENT`.
  - `calc-vba`: **13 TLS/scoped-TLS slots** across `lib.rs:43` (`CODE_CACHE`), `projection.rs:47, 50` (`SESSION_MODELS`, `EVENT_HUBS`), `calcforms.rs:53-63` (`SURFACE`, `DRAWN`, `WINDOWS`, `DUE`, `ANSWER`, `NEXT_WINDOW`, `SHEETS`, `PROJECTS`), `forms.rs:85` (`PRESENTER`), `files.rs:48` (`LOCAL_CLOCK`), `dialog.rs:213, 388` (`WAITING`, `ACTIVE`), `runtime/spreadsheet.rs:127` (`CONTEXT`), `events/source.rs:39, 51-58, 158` (`EVENT_SCOPE`, `OBJECT_DENIALS`, `MISSING`, `RUN_DEPTH`, `DELIVERIES`).
  - `calc-host-vba/src/command.rs:797, 815`: `OWNERS` & `RUN_DEPTH` TLS.
  - `calc-js-host/src/browser_engine.rs:53-57`: `POOL`, `SERVED`, `ON_SETTLED` TLS.
  - `calc-object-model/src/profile/worksheet_function.rs:43`: `AS_APPLICATION: Cell<bool>`.

- **Heavy `Rc<RefCell<...>>` Graphs:** `calc-host` (186 occurrences), `calc-com-host` (111), `calc-vba` (87), `calc-xll-host` (69), `calc-js-host` (34), `calc-host-vba` (26). Nested VBA -> Host -> Recalc -> UDF -> COM/XLL callbacks make `RefCell::borrow_mut()` re-entrancy a systemic risk surface.

---

### 3.3 Thread, Worker, Subprocess & Dynamic Library Spawning

| Location | Mechanism | Purpose & Risk |
|---|---|---|
| `DnaCalc/crates/calc-xll-host/src/worker.rs:39-51` | `thread::Builder` (`xll-calculation-0..N`, max 4) | Runs thread-safe XLL UDFs off STA; proxies `UserFunctionContext` reads over `mpsc`. `receiver.lock().unwrap().recv()` (`line 43`) panics on poison; `Pool::drop` (`line 59`) blocks on `thread.join()` (hangs if a native XLL stalls!). |
| `DnaCalc/crates/calc-js-host/src/v8_engine.rs:119-145` | `thread::spawn` (`Watchdog`) per invocation | Sleeps on `Condvar` until wall deadline and calls `handle.terminate_execution()`. Spawns + joins a brand-new OS thread on **every** V8 invocation (DoS/latency amplification + thread-exhaustion risk under tight loops). |
| `DnaCalc/crates/calc-js-host/src/browser_engine.rs:63-115` | Web `Worker` + `SharedArrayBuffer` + `Atomics.wait` | Runs JS add-ins & Wasm XLL guests (`browser_guest.rs`) in sub-Workers; terminates at wall deadline and swaps to standby Worker. |
| `DnaCalc/crates/calc-vba-debug/src/lib.rs:79-104` | Delegates to `calcvba_debug_agent::SessionDebugger` | Spawns background loopback TCP transport thread calling `Options::wake`, writes `<temp>/calcvba-debug/<pid>.json` rendezvous file. |
| `DnaCalc/crates/calc-xll-host/src/sys/windows.rs:114, 510, 554` & `unix.rs:172, 191, 207` | `LoadLibraryExW` / `dlopen` | Loads third-party native XLLs and `CALL`/`REGISTER.ID` DLLs; Windows companion `XLCALL32.DLL` pre-bound once (`windows.rs:107-117`). |
| `DnaCalc/crates/calc-com-host/src/sysv.rs:1580-1609` | `Command::new("gcc")` + `dlopen`/`dlsym` | Inside `#[cfg(test)]` test helper compiling C COM client fixtures on Linux. |
| `DnaCalc/crates/calc-com-host/src/rtd_native.rs:571` & `tests.rs:1310, 1815` | `thread::spawn` | Cross-thread COM/RTD marshalling tests (note: real RTD servers spawn their own OS threads calling `IRTDUpdateEvent::UpdateNotify`). |
| `DnaCalc/crates/calc-host/src/automation/books.rs:1919` | `thread::spawn` | Test verifying thread-local `HostRuntime` isolation. |

---

### 3.4 Custom `Drop` & Cleanup Lifecycles (62 implementations in scope)

Highest-risk `Drop` implementations (leak-vs-UAF tradeoffs, lock acquisition, or FFI/OS calls during unwind):
- **`calc-xll-host`:**
  - `Pending::drop` (`DnaCalc/crates/calc-xll-host/src/callbacks.rs:207-225`): calls `self.completion.result.lock().unwrap()` (`line 210` — **panics in `Drop` if poisoned!**), deliberately leaks module registration tombstone if native async call hasn't settled.
  - `Module::drop` (`sys/windows.rs:620`, `sys/unix.rs:265`): skips `FreeLibrary`/`dlclose` when `async_issued` is true (`unix.rs:267-269`) to prevent unloading code while add-in threads still execute.
  - `XllHost::drop` (`native.rs:826`), `RtdServers::drop` (`rtd.rs:436`), `Server::drop` (`rtd.rs:265`), `RtdClient::drop` (`rtd.rs:1144`), `Pool::drop` (`worker.rs:59` — joins worker threads), `FrameGuard::drop` (`callbacks.rs:112`).
- **`calc-com-host`:**
  - `Projection::drop` (`projection.rs:579`), `SysvProjection::drop` (`sysv.rs:1355`), `Addin::drop` (`office.rs:115`), `ModuleLease::drop` (`office.rs:45`), `ArrayOwner::drop` (`values.rs:376` — `SafeArrayDestroy`), `ClassRegistration`/`ActiveRegistration`/`WorkbookRegistration`/`RefusingCalls` (`automation.rs:61, 68, 84, 208` — revokes COM registrations / restores `IMessageFilter`).
- **`calc-host`:**
  - `Running::drop` (`runtime/call_stack.rs:28-32` — `borrow_mut()` during unwind), `WorkbookAutomation::drop` (`automation.rs:2304`), `ProgramAutomation::drop` (`automation/program.rs:325`), `HostState::drop` (`state.rs:2126`), `CommandLoan::drop` (`session.rs:623`), `RangeLeases::drop` (`automation.rs:391`), `Snapshot::drop` (`automation/information/snapshot.rs:35`), `SaveLane`/`CalculatingSave` (`save_calculation.rs:83, 408`), `NameCalculation` (`name_calculation.rs:17`).
- **`calc-addin-host`:** `AddinHost::drop` (`host.rs:712` — must drop before `Shell`).
- **`calc-js-host`:** `Watchdog::drop` (`v8_engine.rs:136` — joins watchdog thread), `Live::drop` (`browser_engine.rs:72` — terminates Worker & revokes blob URL), `StartedCall::drop` (`callable.rs:377`), `StreamCall::drop` (`streams.rs:202`).
- **`calc-vba` & `calc-host-vba`:** `ModelObject::drop` (`calc-vba/src/projection.rs:215`), `Subscription::drop` (`projection.rs:195`), `SpreadsheetHost::drop` (`runtime/spreadsheet.rs:307`), `DeliveryScope`/`PausedEvent`/`PausedRun` (`events/source.rs:177, 217, 1542`), `VbaAddin::drop` (`calc-host-vba/src/addin.rs:123`), `AddinRibbon::drop` (`ribbon.rs:188`), `RunDepth::drop` (`command.rs:831`).
- **`calc-office-js` & `calc-xll-page`:** `Executor::drop` (`calc-office-js/src/exec.rs:570`), `AsyncCall::drop` (`calc-xll-page/src/function.rs:273`).

---

### 3.5 Wire, Binary & Serialization Boundaries

1. **`calc-surrogate-wire` (`DnaCalc/crates/calc-surrogate-wire/src/lib.rs:279-452`):**
   - `Decoder::take` checks `MAGIC` (`322`), `VERSION` (`332`), `Flow` (`335`), reserved bytes (`336`), `length > self.limit` (`340`) before buffering payload.
   - **Audit items:** `Decoder::push` (`line 297-301`) appends unboundedly to `self.buffer` if caller pushes chunks faster than calling `next_frame()`; `HEADER_LEN + length` (`line 346, 361`) could overflow on 32-bit if `limit` is near `usize::MAX`; `Outbound::frame` (`line 398`) silently clamps `payload.len() > u32::MAX` to `u32::MAX` while still appending the full `payload` (`line 401`, desyncing the stream!); `self.next += 1` (`line 400`) and `self.last + 1` (`line 442`) unchecked addition.
2. **`calc-addin-host/src/windows_addin.rs` (`lines 81-567`, Linux only):**
   - Custom PE image & resource-directory parser + `lzma-rs` decompression (`LIMIT = 512 MiB` per part at `line 34`, `.expect("eight bytes")` at `line 469`), plus writing rebuilt `.xll` cache files under `$XDG_CACHE_HOME/dnacalc/windows-addins/<DefaultHasher-64bit>/<stem>.xll` (`lines 133-151`).
   - **Audit items:** 64-bit non-cryptographic `DefaultHasher` cache key collision / cache poisoning risk across concurrent processes (`lines 133-135`), `hard_link`/`rename` TOCTOU (`lines 142-149`), LZMA zip-bomb / total unpacked memory across many resources (`512 MiB * N`), PE bounds checks on untrusted `.xll`/`.dll` inputs, and XML escaping in `com_parts` (`line 195` escapes `&`, `"`, `<` into `<DnaLibrary>`).
3. **`calc-office-js` (`wire/messages.rs`, `exec.rs`, `manifest.rs`):**
   - `manifest.rs:284-330`: Custom `quick-xml` DOM builder capped at depth 63 and rejecting `DocType` (`line 317`), with 7 `.unwrap()` calls on stack invariants (`lines 298, 306, 307, 311, 315, 325, 329`). Verify URL/origin validation and size limits on untrusted XML/JSON manifests.
   - `wire/messages.rs:59-145` & `exec.rs`: Deserializes arbitrary client JSON `BatchRequest` (`Op::Root`, `Get`, `Call`, `Set`, `Load`) with client-allocated `u64` object handles and `WireValue::Array { rows, cols, v }`. Verify handle-table growth caps, `rows * cols` validation, and object-release hygiene.
4. **`calc-xll-page` (`wire.rs:123-222`, `callbacks.rs`, `guest.js`):**
   - Binary protocol between host and Wasm XLL Worker. `In::operand` (`wire.rs:149-160`) reads `u32` lengths with `checked_mul(2)` and `split_at_checked`; verify `MAX_CELLS` enforcement on arrays/references, `Out::units` (`u32` truncation at `wire.rs:38`), and `guest.js` linear-memory bounds.
5. **`calc-vba` (`office.rs` & `virtual_fs.rs`):**
   - `office.rs`: Delegates `vbaProject.bin` CFB/OVBA parsing to `calcvba-office`; check `OfficeReadLimits` enforcement on compressed streams and module counts.
   - `virtual_fs.rs:32` (`STORE_MAGIC = b"DNACFS01"`): Binary serialized virtual `C:` filesystem + mount longest-prefix resolution (2,534 LOC); verify path traversal (`..`, ADS, drive-relative paths, case folding) and binary deserialization bounds.
6. **`calc-session-types` & `calc-object-model` (`serde`):**
   - `calc-session-types`: Pure serde data types (54 `serde` occurrences, 0 `unsafe`).
   - `calc-object-model/src/descriptor.rs`: Parses bundled JSON descriptor once via `OnceLock` (`lines 562-575`).

---

### 3.6 High-Risk Production Panicking Paths (Non-Test)

Excluding `tests.rs` and `#[cfg(test)]` modules, highest-risk panic surfaces by blast radius:

1. **Across FFI / COM / XLL ABI Boundaries (Potential UB / Process Abort):**
   - `DnaCalc/crates/calc-xll-host/src/callbacks.rs:415` (`post_macro12` `extern "C"`): `MACRO_POSTS.lock().unwrap()`.
   - `DnaCalc/crates/calc-xll-host/src/callbacks.rs:210` (`Pending::drop`): `self.completion.result.lock().unwrap()`.
   - `DnaCalc/crates/calc-com-host/src/sysv.rs:149, 152, 278, 305` (`sys_safe_array_destroy`, `sys_alloc_string_len`, `sys_free_string` `extern "C"`): `Layout::from_size_align(...).expect(...)` without `catch_unwind`.
   - `DnaCalc/crates/calc-com-host/src/in_process.rs:142` (`DllRegisterServer`): `tlb.parent().expect(...)` without `catch_unwind`.
   - `DnaCalc/crates/calc-ffi-functions/src/lib.rs:536` (`dna_length` `extern "system"`): `.expect("a text ends")` without `catch_unwind`; `page.rs:22` (`dna_memory`/`dna_memory_free`): `Layout::from_size_align(...).expect(...)`.
   - `DnaCalc/crates/calc-js-host/src/v8_engine.rs:74` (`budget_free` `extern "C"`): `Layout::from_size_align(...).expect(...)` without `catch_unwind`.
2. **In Core Host / Worker / VBA Runtime (Crash / DoS):**
   - `DnaCalc/crates/calc-xll-host`: 36 prod panic-paths (`callbacks.rs`: 13, `rtd.rs`: 6, `native.rs`: 5, `worker.rs`: 4 incl. `receiver.lock().unwrap()` at `L43`, `invoke.rs`: 3).
   - `DnaCalc/crates/calc-vba`: 50 prod panic-paths (`projection.rs`: 14, `virtual_fs.rs`: 8, `descriptor.rs`: 6, `events/source.rs`: 4, `runtime/mod.rs`: 4).
   - `DnaCalc/crates/calc-host`: 464 prod panic-paths across 89 files (concentrated in `tables.rs`: 60, `copy_metadata.rs`: 31, `actions.rs`: 28, `session.rs`: 20, `automation.rs`: 19, `filter.rs`: 16, `automation/report.rs`: 15, `shift.rs`: 14) — many are `CellKey::new(...).unwrap()` / `GridArea::new(...).unwrap()` coordinate math assumptions that can panic on edge-of-sheet (`row = 1_048_576`, `col = 16_384`) inputs!
   - `DnaCalc/crates/calc-object-model`: 37 prod panic-paths (`command_bars.rs`: 18, `addin_calls.rs`: 5, `descriptor.rs`: 4, `geometry.rs`: 4).
   - `DnaCalc/crates/calc-com-host`: 23 prod panic-paths (`sysv.rs`: 7, `office.rs`: 3, `projection.rs`: 3, `runtime.rs`: 3, `values.rs`: 2).
   - `DnaCalc/crates/calc-js-host`: 14 prod panic-paths; `calc-host-vba`: 10; `calc-office-js`: 9; `calc-hosting-ffi`: 9; `calc-ffi-functions`: 11; `calc-ffi-formulas`: 6; `calc-xll-page`: 5; `calc-surrogate-wire`: 3.

---

## 4. Prioritized Ordered Audit Queue (Pass 2 & Pass 3)

Ordered by **blast radius × memory/ABI risk × state complexity**:

| Priority | Slice ID | Target Crates / Modules | Core Focus for Pass 2/3 Deep Audit |
|---:|---|---|---|
| **P1** | **H-1** | `calc-ffi-functions`, `calc-ffi-formulas`, `calc-hosting-ffi` (~3.5k LOC, 231 `unsafe`) | Null-pointer checks (`dna_workbook_*`, `dna_give_file`, `dna_copy`, `dna_memory_free`), missing `catch_unwind` exports (`dna_engine_new`, `dna_last_error`, `dna_length`, `Dll*`), `dna_last_error` dangling pointer / `RefCell` UB, ungated `std::fs` portability violation in `calc-hosting-ffi`, and `com.rs` `Guarded` vs `Unguarded` + `std::fs` trust boundary. |
| **P2** | **H-2** | `calc-com-host` Windows Core (`runtime.rs`, `dispatch.rs`, `values.rs`, `in_process.rs`, `projection.rs`, `automation.rs`, `build.rs`/`generate.rs`) | Generated vtable ABI soundness, `Wrapper`/`TearOff` lifetime & cross-thread `Release` (`Apartment::retired`), `VARIANT`/`SAFEARRAY`/`BSTR` ownership & double-free/leak paths, missing `catch_unwind` in `in_process.rs` & `runtime.rs`, STA/re-entrancy safety. |
| **P3** | **H-3** | `calc-com-host` Linux SysV & Office/RTD (`sysv.rs`, `office.rs`, `office/*`, `rtd_native.rs`, `events.rs`) | Hand-rolled SysV x86_64 `BSTR`/`SAFEARRAY`/`VARIANT` `alloc`/`dealloc` & `extern "C"` panics, null-`this` / refcount overflow, foreign COM sink re-entrancy (`Advise`/`Unadvise` during event delivery), RTD free-threaded `IMarshal` sink lifecycle. |
| **P4** | **H-4** | `calc-xll-host` Core ABI, Callbacks & Dynamic Invoke (`callbacks.rs`, `invoke.rs`, `call.rs`, `native.rs`, `calc-xll-abi`, `platform/calc-xll-shim`) | `post_macro12` unwind/poison/unbounded queue, `Pending::drop` panic-on-poison, TLS `FRAME` lifetime erasure & re-entrancy, `libffi` signature marshalling & in-place mutable buffer bounds, `XLOPER12` `from_oper` & `xlFree`/`xlAutoFree12` double-free/leak paths, `variadic.c` + `Excel12v`. |
| **P5** | **H-5** | `calc-xll-host` Loaders, Worker Pool & C-ABI RTD (`sys/windows.rs`, `sys/unix.rs`, `worker.rs`, `rtd.rs`) | `LoadLibraryExW`/`dlopen`/`DbgHelp`/xlOil teardown memory safety, `Pool::drop` hang/poison risk, `rtd.rs` `collect` & leaked `Events` C callbacks (`catch_unwind` + null checks + thread safety). |
| **P6** | **H-6** | `calc-macro-security`, `calc-host-vba` (`trust.rs`, `command.rs`, `book.rs`, `macro_files.rs`), `calc-vba` Security/FS/Bridge (`virtual_fs.rs`, `office.rs`, `projection.rs`, `runtime/spreadsheet.rs`, `events/source.rs`) | End-to-end macro trust gate (`Off`/`Guarded`/`Unguarded`, MOTW/Network bypasses), `virtual_fs` path traversal & binary store parsing, `vbaProject.bin` OVBA parser limits, 13 TLS slots & `RefCell` re-entrancy during nested VBA/event/UserForm execution, `HostObject` / native `IDispatch` `unsafe` bridges. |
| **P7** | **H-7** | `calc-js-host` (`v8_engine.rs`, `quickjs.rs`, `browser_engine.rs`, `browser_guest.rs`, `streams.rs`) & `calc-office-js` (`exec.rs`, `manifest.rs`, `wire/messages.rs`) & `calc-xll-page` | V8 `Budget` allocator wrap-around/thread-safety & per-call `Watchdog` thread DoS, QuickJS `LATER` prototype-pollution/timer bounds, BrowserWorker CSP/`import()`/SharedArrayBuffer bounds, `calc-office-js` XML manifest unwraps & batch handle-table/array DoS, `calc-xll-page` binary wire bounds. |
| **P8** | **H-8** | `calc-addin-host` (`windows_addin.rs`, `host.rs`, `js.rs`) & `calc-surrogate-wire` & `calc-vba-debug` | `windows_addin.rs` untrusted PE/LZMA decompression limits, `DefaultHasher` cache collision & `hard_link`/`rename` TOCTOU, XML injection in `com_parts`; `calc-surrogate-wire` unbounded `Decoder::push`, `u32::MAX` payload length desync, overflow checks; `calc-vba-debug` temp-dir rendezvous security. |
| **P9** | **H-9** | `calc-host` Runtime, CallStack, Automation & Edge-of-Grid Panics (`runtime/call_stack.rs`, `automation.rs`, `automation/books.rs`, `session.rs`, `tables.rs`, `actions.rs`, `copy_metadata.rs`) + `calc-object-model` | `CallStack` lifetime-erasure & `Running::drop` unwind double-borrow, `HostRuntime` `ManuallyDrop` TLS & `Actor`/`Grant` privilege enforcement, `WorkbookAutomation` `RefCell` borrow-conflict paths, and systematic sweep of edge-of-sheet `CellKey::new`/`GridArea::new` `.unwrap()` panics (464 prod panic-paths). |
