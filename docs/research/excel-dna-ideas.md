# Excel-DNA Ideas Study & DNA Calc Add-In Hosting Review (`dc-xiqbe`)

**Date:** 2026-12-01  
**Excel-DNA source studied:** `https://github.com/Excel-DNA/ExcelDna` commit `9f4798e4cd5483e32163c17bf7104c4e79b45494` (2026-11-23, zlib licence; owner's open-source project)  
**DNA Calc crates & docs reviewed:** `crates/calc-xll-abi`, `crates/calc-xll-host`, `crates/calc-addin-host`, `crates/calc-com-host`, `platform/calc-xll-shim`, and `docs/architecture/{HOSTING_API,API_FACES,XLL_COM_HOSTING,ADDIN_SURROGATE,ONECALC_ADDINS,ASYNC_IN_CELLS,C_API_COMMANDS}.md`, `docs/design/PORTABLE_EXECUTION.md`  
**Clean-room boundary:** Excel-DNA is public zlib-licensed open-source code and was read directly; Excel itself remains strictly subject to `docs/plan/CLEAN_ROOM.md` (documented public interfaces and external observation only).

---

## 1. Executive Summary

Studying Excel-DNA alongside DNA Calc's XLL, COM, and unified add-in hosting layers yields two main conclusions:

1. **Architecturally, DNA Calc is cleaner than Excel-DNA wherever owning the engine removes the need for Excel-side workarounds.** Excel-DNA has to tunnel async/streaming values through synthetic COM RTD servers with dummy `double` counters, temporary `HKCU\Software\Classes` registry keys, Win32 `AccessibleObjectFromWindow` window-tree scraping, and `DummyComAddIn` swaps. DNA Calc's `ExternalLedger` (`ASYNC_IN_CELLS.md`), declarative `ObjectModel` (`API_FACES.md`), `CallableTable`, and capability-based security lattice (`PORTABLE_EXECUTION.md`) solve those problems directly in the engine without registry writes or Win32 window-scraping.
2. **In the XLL host implementation details, Excel-DNA exposes five concrete bugs, gaps, and hot-path costs in DNA Calc's crates today** — most notably:
   - `AddinHost::unload` never runs `xlAutoRemove` before `xlAutoClose`, which prevents Excel-DNA from running `IExcelAddIn.AutoClose()`, tearing down Ribbon/message-window state, unloading its ALC/AppDomain, or releasing its self-`LoadLibrary` pin (`dc-xiqbe.1`);
   - `XL_SREF` / `xlSheetId` / `SheetMap` mishandles unqualified and non-ASCII sheet names, fails `ExcelReference` coercion when `set_sheet` was not called, and scans `SheetMap` linearly (`dc-xiqbe.2`);
   - `calc-xll-host` and `calc-xll-shim` assume `GetModuleHandle(NULL)` exports `MdCallBack12` on Windows and require a custom symbol on Unix, breaking embedded library hosts (`python.exe`, `dotnet.exe`, `cargo test` per `HOSTING_API.md`) even though Excel-DNA already exports the standard `SetExcel12EntryPt` (`dc-xiqbe.3`);
   - `$` worker-pool calls repeat OS loader syscalls (`GetModuleHandleExW`/`dlopen`), `libffi::Cif` construction, and `BTreeMap`/`RegistrationInfo` clones on every evaluation, while `Arena` and `DLL_FREE` allocate individual heap boxes and re-query `GetProcAddress("xlAutoFree12")` per call (`dc-xiqbe.4`);
   - `AddinHost` uses a fragile registration-id `floors` heuristic that misattributes any deferred/macro registration (such as Excel-DNA `QueueAsMacro` registrations) to whichever XLL loaded last (`dc-xiqbe.5`).

---

## 2. Where DNA Calc's Design Is Already Stronger Than Excel-DNA's

### 2.1 Engine-native async & streaming substrate vs. RTD dummy-counter tunnelling
Because Excel's native `>..X$` async UDF contract cancels in-flight calls during user interaction and Excel's COM `IRtdServer.RefreshData` `VARIANT` path truncates strings longer than 255 characters (`Source/ExcelDna.Integration/ExcelRtdServer.cs:97-100`) and persists `#N/A` quirks in `volatileDependencies.xml`, Excel-DNA tunnels `Task<T>`, `IObservable<T>`, and `ExcelAsyncUtil.Run` through an internal `ExcelObserverRtdServer` (`Source/ExcelDna.Integration/ExcelRtdObserver.cs:245-268`):
- Every process launch creates a fresh `RtdSrv_<guid>` `ProgId` under `HKCU\Software\Classes\...` (`Source/ExcelDna.Integration/ExcelRtd.cs:129-149`).
- `TopicUpdater` never sends the real UDF value through COM RTD; it increments a `double` counter `(val + 1) % (2^52 - 1)` (`ExcelRtdObserver.cs:181-197, 354-355`) to nudge Excel into re-evaluating the outer XLL wrapper UDF, which then reads `_value` out of a managed dictionary inside the same process.

DNA Calc's `ExternalLedger` and continuation design (`docs/architecture/ASYNC_IN_CELLS.md`, `crates/calc-fml/src/rtd.rs`) owns the calculation graph directly:
- Host-registered functions (Rust, JS, Python, C# via `HOSTING_API.md`) publish full `CalcValue` payloads (arbitrary-length strings, arrays, errors, rich values) directly into the sequenced `ExternalLedger` with incarnation/generation tokens (P07), zero COM marshalling, and zero Windows registry writes.
- Legacy XLL `>..X$` async functions and COM `IRtdServer` add-ins (`crates/calc-com-host/src/rtd_native.rs`) plug into that exact same substrate (`dc-26wtr.4`, `dc-26wtr.5`), so Excel-DNA's `ExcelObserverRtdServer` works unmodified on Windows while native DNA Calc add-ins never need the RTD counter indirection at all.

### 2.2 One declarative `ObjectModel` + `CallableTable` vs. Win32/COM window-scraping
In Excel-DNA, obtaining the host `Application` object (`Source/ExcelDna.Integration/Excel.cs:150-354, 416-500`) requires:
1. Calling `xlGetHwnd` (decoding signed/truncated 32-bit `HWND` lo-words) or `EnumThreadWindows` to find an `"XLMAIN"` window;
2. Enumerating child windows for `"EXCEL7"` and calling `Oleacc!AccessibleObjectFromWindow(hWnd, OBJID_NATIVEOM, IID_IDispatch)` to read `.Application` (watching out for `ProtectedViewWindow` sandboxes);
3. If no workbook is open during `xlAutoOpen`, calling `xlcNew(5)`, `xlcWorkbookInsert(6)`, scraping the temporary window, and calling `xlcFileClose(false)` (`Excel.cs:325-354`).

DNA Calc's architecture (`docs/architecture/API_FACES.md`, `docs/architecture/HOSTING_API.md`) defines the entire `Application`/`Workbook`/`Worksheet`/`Range` surface once as a portable `ObjectModel` descriptor:
- On Windows, `crates/calc-com-host/src/office.rs:694-900` (`ExcelWindowTree`) projects `"XLMAIN"` -> `"XLDESK"` -> `"EXCEL7"` and answers `WM_GETOBJECT` (`OBJID_NATIVEOM`) from the same `Projection`, so unmodified Excel-DNA `.xll` binaries find `Application` immediately.
- Outside COM (`calc-hosting`, Python, .NET, Office.js, WASM, Formula Explorer Skin 0), embedders and add-ins talk to the same `ObjectModel` and `CallableTable` directly with zero Win32, `Oleacc`, or registry dependencies.

### 2.3 Structural execution policy vs. `AutomationSecurityOverride`
To load dynamic Ribbon/CTP `ExcelComAddIn` instances when a user's macro security is set to "Disable all macros without notification", Excel-DNA temporarily mutates `Application.AutomationSecurity = 1` (`msoAutomationSecurityLow`) around `COMAddIns.Update()` and restores it in `Dispose()` (`Source/ExcelDna.Integration/ComInterop/ComRegistration.cs:556-594`). DNA Calc enforces `Off` / `Guarded` / `Unguarded` structurally at the host boundary (`docs/design/PORTABLE_EXECUTION.md`) without mutating user settings, and provides an out-of-process boundary (`docs/architecture/ADDIN_SURROGATE.md`) that in-process XLL loaders cannot offer.

### 2.4 Boundary verification, raw snapshots, and transactional `xlAutoOpen` rollback
DNA Calc's `calc-xll-abi` and `calc-xll-host` enforce invariants that Excel-DNA leaves to C/C++ caller discipline:
- **Unaligned raw 32-byte snapshots before pointer traversal** (`crates/calc-xll-abi/src/lib.rs:184-193`, `crates/calc-xll-host/src/invoke.rs:429-440`): malformed or misaligned `XLOPER12` returns become structured diagnostics with hex snapshots instead of undefined-behaviour dereferences.
- **Explicit frame-state machines** (`crates/calc-xll-host/src/callbacks.rs:28-51, 295-310`): `FrameKind::FreeOnly` blocks every C API call except `xlFree` inside `xlAutoFree12`; `uncalced: Cell<bool>` rejects any subsequent callback in the same UDF invocation once `xlCoerce` returns `xlretUncalced` (`64`), matching Excel's array/abort rule cleanly.
- **Transactional `xlAutoOpen` rollback** (`crates/calc-xll-host/src/native.rs:207-243`): if `xlAutoOpen` returns `0`, `XllHost` restores `registrations`, `names`, and `uses` across previously loaded add-ins and drops callback allocations owned by the failed load.

---

## 3. Useful Nuggets from Excel-DNA

### 3.1 Loader, Fixed Jump Table, `SetExcel12EntryPt`, & Collectible Isolation
- **Two-tier native/managed decoupling via `XlAddInExportInfo` (v10) and static `f0..f9999` jump stubs** (`Source/ExcelDna.Host.Shared/addin.cpp:33-65`, `Source/ExcelDna.Loader/XlAddIn.cs:28-50, 113-170, 219-226`):
  - The native `.xll` exports all standard `xlAuto*` functions plus 10,000 tiny static assembly thunks (`f0`..`f9999`) backed by `PFN thunks[10000]`.
  - Managed `XlAddIn.Initialize` receives a single `XlAddInExportInfo*` struct, populates the `xlAuto*` managed function pointers, and receives `SetJump(int fi, IntPtr pfn)`. Each UDF gets an `ExportedSymbol = "f{index}"` wired via `SetJump` before `xlfRegister`. Unlike xlOil (`crates/calc-xll-host/src/sys/windows.rs:16-140`), Excel-DNA never patches its in-memory PE export directory.
- **`SetExcel12EntryPt` for non-`EXCEL.EXE` hosts** (`Source/ExcelDna.Host.Shared/addin.cpp:216-224`, `Source/ExcelDna.Loader/XlCallImpl.cs:78-107`):
  - When `GetModuleHandle(NULL)` does not export `MdCallBack12` (for example in Excel 2010 HPC cluster hosts or custom engines), the host calls the XLL's `SetExcel12EntryPt(PFNEXCEL12)` export, which forwards the callback pointer into managed `XlCallImpl.SetExcel12EntryPt` before `xlAutoOpen`.
- **AppDomain (.NET Framework) vs. Collectible `AssemblyLoadContext` (.NET 6+) vs. NativeAOT** (`Source/ExcelDna.Host/host.cpp`, `Source/ExcelDna.ManagedHost/AddInInitialize.cs:21-98`, `ExcelDnaAssemblyLoadContext.cs:11-57`, `Source/ExcelDna.Host.NativeAOT/host.cpp:47-105`):
  - On modern .NET, each add-in loads in an `AssemblyLoadContext(name: fullPathXll, isCollectible: true)` so multiple Excel-DNA add-ins isolate conflicting NuGet dependency versions and can unload cleanly on `xlAutoRemove`.
  - On NativeAOT (`ExcelDna.Host.NativeAOT/host.cpp`), the managed add-in and native XLL link statically into a single native binary with zero `hostfxr` lookup; a Roslyn generator (`Source/ExcelDna.SourceGenerator.NativeAOT/MarshalGenerator.cs:27-164`) emits exact-arity `Act0..Act255`/`Func0..Func255` delegates and trims unused arities (cutting `ExcelDna.Integration.dll` from ~2.37 MB to ~320 KB, commit `9f4798e4cd`).

### 3.2 Registration Pipeline, Lazy Wrappers, & Excel Name-Table Quirks
- **Lazy marshalling compilation (`XlDirectMarshalLazy` + `PublicationOnly`)** (`Source/ExcelDna.Loader/XlDirectMarshal.cs:27-39, 197-224`, `XlDirectMarshalLazy.cs:11-22`):
  - Compiling LINQ `Expression` marshalling trees for thousands of UDFs during `xlAutoOpen` stalls startup. Excel-DNA instead points each unmanaged thunk at a tiny `Lazy<Delegate>(factory, LazyThreadSafetyMode.PublicationOnly)` wrapper: `xlAutoOpen` finishes immediately, the real marshalling expression compiles on first invocation of each UDF, and subsequent calls read `_lazyDelegate.Value` lock-free.
- **Reverse-alphabetical `xlfRegister` sorting** (`Source/ExcelDna.Loader/XlRegistration.cs:132-135`):
  - Before calling `xlfRegister`, Excel-DNA sorts UDFs in **reverse case-insensitive alphabetical order** (`StringComparer.OrdinalIgnoreCase`, reversed), citing `benf.org/excel/regcost`: in Excel, forward-sorted `xlfRegister` calls trigger `O(N^2)` shifts in Excel's internal name table, whereas reverse order inserts at the front/end in `O(N)`. (DNA Calc's `BTreeMap<String, u64>` in `crates/calc-xll-host/src/native.rs:111` is already `O(N log N)` regardless of order — a nice confirmation that we have no quadratic cliff.)
- **Composable `LambdaExpression` registration pipeline (`ExtendedRegistration`)** (`Source/ExcelDna.Integration/ExtendedRegistration/Registration.cs:35-107`, `ParamsRegistration.cs:31-237`, `AsyncRegistration.cs:37-442`, `FunctionExecutionRegistration.cs:34-188`):
  - Treats every UDF registration `(LambdaExpression, ExcelFunctionAttribute, List<ExcelArgumentAttribute>)` as an immutable value transformed through composable passes: `Range` -> custom processors -> parameter conversions -> `Async`/`Observable` wrapper -> `params T[]` expansion (up to 125 `Q` arguments, trimming trailing `ExcelMissing` values at call time) -> `ObjectHandles` -> aspect-oriented `IFunctionExecutionHandler` (`OnEntry`/`OnSuccess`/`OnException`/`OnExit`).
  - *Takeaway for `HOSTING_API.md` (.NET & Python SDKs):* this pipeline pattern lets host-SDK authors layer caching, logging, unit conversion, and `params`/`*args` expansion purely on top of `Engine::register_function` without complicating `calc-engine`.
- **Self-introspection hidden UDF `RegistrationInfo_<guid>`** (`Source/ExcelDna.Integration/RegistrationInfo.cs:20-80`, `XlRegistration.cs:95-126`):
  - Every Excel-DNA add-in automatically registers a hidden (`macro_type = 0`) UDF `RegistrationInfo_<md5_of_xll_path>(version)` returning a 2D array of `[row 0: [PathXll, registrationInfoVersion], rows 1..N: full xlfRegister argument vectors]`. Passing the previously seen `version` short-circuits to `#NUM!` so companion tools like `ExcelDna.IntelliSense` poll add-in metadata across add-in boundaries via `xlUDF` with zero shared DLL dependencies.
  - *Note for DNA Calc:* our `RegistrationInfo::descriptor()` (`crates/calc-xll-host/src/native.rs:63-99`) already extracts rich `CallableDescriptor` metadata natively for Formula Explorer / IntelliSense, while supporting hidden `macro_type = 0` UDFs via `XllHost::udf` (`native.rs:344-354`) keeps `RegistrationInfo_<guid>` working for third-party XLLs.
- **Function Wizard `. ` truncation & ghost-name cleanup dance** (`Source/ExcelDna.Loader/XlRegistration.cs:223-231, 313-339, 361-374`):
  - Excel's Function Wizard bleeds adjacent memory unless the last argument description (or function description for 0-arg UDFs) ends with `". "`, and truncates strings at 255 chars; Excel-DNA truncates at 253 chars and appends `". "`.
  - When unregistering a UDF, `xlfUnregister(registerId)` alone leaves the name in Excel's Function Wizard; Excel-DNA re-registers `"xlAutoRemove"` as a `macro_type = 2` command under `mi.Name`, calls 1-arg `xlfSetName(mi.Name)` to delete the name, and calls `xlfUnregister(fakeRegisterId)`. (DNA Calc's `callbacks.rs:818-834` and `1326-1379` already handle 1-arg `XLF_SET_NAME` deletion and command re-registration!)

### 3.3 Marshalling (`XlMarshalContext`)
- **Thread-local fixed return slots & two-pass contiguous array buffers** (`Source/ExcelDna.Loader/XlDirectMarshal.cs:16-24`, `Source/ExcelDna.Loader/XlMarshalContext.cs:14-70, 837-1274`):
  - Each calculation thread owns one permanent `[ThreadStatic] XlMarshalContext` holding preallocated unmanaged return slots: one `XlOper12`, one 64 KiB `XlString12` buffer, one `double`, and one `short`. Scalar and string returns make **zero** heap allocations and **never** set `xlbitDLLFree` (the slot stays valid until the next call on that same thread).
  - For `object[,]` arrays (`XlMarshalContext.cs:882-1259`), Pass 1 allocates `[1 header XlOper12 + R*C element XlOper12s]` in one contiguous block while summing `cbNativeStrings` and `numReferences`; Pass 2 allocates at most **one** contiguous string block (`_pNativeStrings`) and **one** contiguous reference block (`_pNativeReferences`), patching interior pointers.
  - **Smart `xlbitDLLFree` cutoff (`XlMarshalContext.cs:1255`)**: `XlBitDLLFree` is set **only** when total array memory exceeds `65,535` bytes; smaller arrays stay parked in the thread-local `XlMarshalContext` and are freed lazily at the start of the next array return on that thread (`FreeMemory(false)`), eliminating a second native->managed transition (`xlAutoFree12`) on small/medium array returns!
- **Pre-boxed common constants** (`XlMarshalContext.cs:17-18, 392-395, 439-444`): `0.0` and `1.0` inside `object[,]` inputs reuse static `boxedZero` / `boxedOne` instances alongside singletons `ExcelEmpty.Value`, `ExcelMissing.Value`, and `ExcelError.*`, cutting allocation pressure on sparse/flag-heavy grids.
- **`XL_SREF` -> `ExcelReference` conversion via `GetCurrentSheetId12()`** (`XlMarshalContext.cs:488-498`, `Source/ExcelDna.Loader/XlCallImpl.cs:136-181`):
  - Because `ExcelReference` always stores an explicit `SheetId` (`IDSHEET`), whenever Excel passes an `XL_SREF` (same-sheet reference without `idSheet`), Excel-DNA calls `xlfCaller` -> if `SRef`, `xlSheetNm(SRef)` -> `xlSheetId(sheetName)`! (Directly motivates Suggestion #2 / `dc-xiqbe.2`.)

### 3.4 Async, RTD, Object Handles, & the Main-Thread Queue
- **`Lossless` vs. `Latest` observable streaming** (`Source/ExcelDna.Integration/ExcelRtdObserver.cs:282-339`, `ExcelObservableOptions.cs`):
  - Standard RTD coalesces rapid updates between recalcs; `ExcelRtdLosslessObserver` maintains a `Queue<object>` per topic and advances the RTD topic while items remain queued so every intermediate value is observed by a recalc wave.
- **RTD-backed Object Handles with automatic cell-liveness disposal** (`Source/ExcelDna.Integration/ObjectHandles/ObjectHandler.cs:14-27`, `HandleInfo.cs:6-32`):
  - One of Excel-DNA's best ideas: `ObjectHandler.GetHandle(tag, args, maker)` stores an in-memory object (`IDisposable` model, connection, curve, tensor) under `"Type:1"` and returns that handle string via `ExcelAsyncUtil.Observe` **without** calling `observer.OnCompleted()`.
  - Because the underlying RTD topic stays subscribed for exactly as long as at least one formula cell calls that handle creator with those inputs, the moment the user edits, deletes, or closes the last cell holding that handle, the engine calls `DisconnectData`, which invokes `HandleInfo.Dispose()` -> `ObjectHandler.Remove()` -> `((IDisposable)UserObject).Dispose()`!
  - *Takeaway for `HOSTING_API.md`:* because DNA Calc already has `RtdLedger` / `ExternalLedger` topic lifecycle (`connect` / `disconnect` across recalc waves), Python and .NET SDKs built on `HOSTING_API.md` can offer zero-leak cell-scoped object handles (`#[dna_handle]` / `[DnaObjectHandle]`) out of the box using the exact same topic-liveness trick!
- **`SynchronizationWindow` (`HWND_MESSAGE` + `WM_UPDATENOTIFY` + `WM_SYNCMACRO`)** (`Source/ExcelDna.Integration/ExcelSynchronizationContext.cs:187-710`):
  - Creates a message-only window (`HWND_MESSAGE = -3`) on the main thread separating two channels:
    1. `WM_UPDATENOTIFY`: coalesces background threads' `IRTDUpdateEvent.UpdateNotify()` calls onto the STA thread (`Interlocked.Exchange` flag avoids flooding the Win32 message queue).
    2. `WM_SYNCMACRO` (`ExcelAsyncUtil.QueueAsMacro`): checks `LPenHelper(xlGetFmlaInfo) == xlModeReady` (`0`), invokes `Application.Run("SyncMacro_<guid>", 0.0)` checking for `0.0` return, arms a `250 ms` `SetTimer` retry on `RPC_E_SERVERCALL_RETRYLATER` / `RPC_E_CALL_REJECTED` / `VBA_E_IGNORE` / `0x800A03EC`, and if `PostMessage` fails with `ERROR_NOT_ENOUGH_QUOTA` (`1816`), spawns a helper retry thread until queue space opens.
- **Excel 2310+ `DummyComAddIn` swap** (`Source/ExcelDna.Integration/ComInterop/ExcelComAddInHelper.cs:112-141`):
  - Starting in Excel Version 2310, `COMAddIns.Update()` connects newly registered `HKCU` COM add-ins immediately during `Update()`. Excel-DNA registers a no-op `DummyComAddIn` in its `SingletonClassFactory` during `Update()` -> `Connect = false`, swaps the factory instance to the real `ExcelRibbon`/`ExcelComAddIn`, and sets `Connect = true`. (Note: DNA Calc's `crates/calc-com-host/src/addins/native.rs` handles both paths cleanly.)
- **`XlCall.Suspend()` guard around RTD callbacks** (`Source/ExcelDna.Integration/XlCall.cs:1154-1175`, `Source/ExcelDna.Loader/RtdWrapperHelper.cs`):
  - Sets `[ThreadStatic] _suspended = true` during `IRtdServer` methods so accidental C API calls inside RTD callbacks fail fast with `XlReturnFailed` instead of calling `MdCallBack12` outside an XLL frame.

### 3.5 Caching, Volatility, Lifecycle, Error Handling, & Logging
- **Function caching & volatility** (`Source/ExcelDna.Loader/XlMethodInfo.cs:149-185`):
  - Appends `!` only when `IsVolatile = true`, `#` when `IsMacroType = true`, and `$` when `IsThreadSafe && !IsMacroType` (refusing `$` + `#` combination, just as `calc-xll-abi/src/signature.rs` models). Excel-DNA intentionally leaves memoization out of core (`ExtendedRegistration` lets add-ins wrap pure `LambdaExpression`s in custom caches or `ExcelAsyncUtil.Observe`). Note: DNA Calc's subtle `#` + `R`/`U` static-vs-call-start volatility nuance is already tracked by open bead **`dc-6332.11`**.
- **Two-step `xlAutoRemove` + `xlAutoClose` lifecycle** (`Source/ExcelDna.Host.Shared/addin.cpp:100-178`, `loader.cpp:33-52`, `Source/ExcelDna.Loader/XlAddIn.cs:300-354`):
  - Because Excel calls `xlAutoClose` *before* showing a cancellable "Save changes to Book1?" prompt on exit, Excel-DNA makes `xlAutoClose` a **near no-op** unless `xlAutoRemove` ran first! Only `xlAutoRemove` sets `removed = true`, runs `IExcelAddIn.AutoClose()`, unloads CustomUI, tears down `SynchronizationWindow`, unloads the ALC/AppDomain, and allows the subsequent `xlAutoClose` to call `UnlockModule()`. (Directly motivates Suggestion #1 / `dc-xiqbe.1`.)
- **Exception boundary & `IsExceptionSafe` trade-off** (`Source/ExcelDna.Loader/XlMethodInfo.cs:156-185`, `XlMarshalContext.cs`, `ExcelIntegration.cs:318-333`):
  - By default (`IsExceptionSafe = false`), even `double`-returning C# functions are registered as `Q` (`XLOPER12*`) rather than `E` (`double`) so an unhandled exception can be routed through `RegisterUnhandledExceptionHandler` (defaulting to `#VALUE!`) instead of crashing or returning `NaN`. Setting `IsExceptionSafe = true` opts into raw `E`/`D`/`J` unboxed signatures for maximum FFI throughput.
- **Single `TraceSource` event-ID multiplexing** (`Source/ExcelDna.Integration/Logging.cs:40-120`):
  - Uses one `System.Diagnostics.TraceSource("ExcelDna.Integration")` with typed `LogDisplayTraceListener` event IDs (`Initialization`, `Registration`, `ComAddIn`, `Rtd`, `Marshal`) feeding a non-modal `LogDisplay` window on errors without coupling the loader to any UI framework.

---

## 4. Ranked Concrete Improvement Suggestions for DNA Calc

Ranked highest-to-lowest value to DNA Calc. Each suggestion has been filed as an open child bead of `dc-xiqbe` so no remainder lives only in this report.

*(Existing open beads **not** duplicated here: `dc-6332.11` for `#` + `R`/`U` volatility semantics; `dc-58e8s` for `XLC_MESSAGE` status-bar routing; `dc-26wtr.4` / `dc-26wtr.5` for XLL async & RTD on `ExternalLedger`; `dc-tulby` / `dc-viod1` for the Linux Excel-DNA port; `dc-oiypi` for `HOSTING_API.md` M2; `dc-yn0th` for add-in surrogate architecture.)*

### 4.1 Rank 1 — Separate Add-In Manager removal (`xlAutoRemove` -> `xlAutoClose`) from `UNREGISTER`/shutdown (`xlAutoClose` only)
- **Child bead:** **`dc-xiqbe.1`**
- **Our files:**
  - `crates/calc-xll-host/src/native.rs:554-609` (`XllHost::unload`, `XllHost::close`, `unload_module`)
  - `crates/calc-addin-host/src/host.rs:178-212` (`AddinHost::load`, `AddinHost::unload`)
- **Problem:** `XllHost::unload` and `AddinHost::unload` only call `xlAutoClose` (matching the XLM `UNREGISTER` trace route). As §3.6 (`addin.cpp:100-178`, `XlAddIn.cs:300-354`) shows, Excel-DNA treats `xlAutoClose` without a preceding `xlAutoRemove` as a cancellable workbook-close hint and skips **all** teardown: `IExcelAddIn.AutoClose()` never runs, Ribbon/CustomUI and `SynchronizationWindow` stay alive, the collectible `ExcelDnaAssemblyLoadContext` / `AppDomain` is not unloaded, and `UnlockModule()` never balances `LockModule()`'s self-`LoadLibrary`, leaving the `.xll` mapped and file-locked on Windows! Additionally, `AddinHost::unload` checks `loaded == path` (`host.rs:207`) without canonicalizing, unlike `XllHost::unload` (`native.rs:555`).
- **Concrete change:** Keep `XllHost::close()` and `XllHost::unload()` (`UNREGISTER` route) calling `xlAutoClose` only; add `XllHost::remove(&self, path: &Path)` (invoked by `AddinHost::unload`) that runs `xlAutoRemove` (if exported) inside a `Frame::lifecycle` (supporting `xlfUnregister` / `xlfSetName` / COM disconnect callbacks) followed by `xlAutoClose` and `remove_module`; normalize `PathBuf` consistently in `AddinHost::load`/`unload`.
- **Expected gain:** Full, leak-free user add-in unload in DNA Calc and Formula Explorer — `IExcelAddIn.AutoClose()` runs, UI/COM resources release, and `.xll` files unlock on Windows so developers can rebuild an add-in in place without restarting DNA Calc.
- **Proving test:** Portable XLL fixture exporting `xlAutoOpen`, `xlAutoRemove` (running Excel-DNA's `xlfUnregister` + command `xlfRegister` + 1-arg `xlfSetName` + `xlfUnregister` sequence), and `xlAutoClose`, plus self-pinning its module handle until `xlAutoRemove` precedes `xlAutoClose`: verify `XllHost::close()` invokes `["xlAutoOpen", "xlAutoClose"]` while `AddinHost::unload()` invokes `["xlAutoOpen", "xlAutoRemove", "xlAutoClose"]`, removes all names/callables, handles relative vs canonical paths, and unmaps the module.

### 4.2 Rank 2 — Fix `XL_SREF` / `xlSheetId` / `SheetMap` round-trip for Excel-DNA `ExcelReference` arguments
- **Child bead:** **`dc-xiqbe.2`**
- **Our files:**
  - `crates/calc-xll-abi/src/value.rs:10-23, 326-343` (`SheetMap`, `from_oper`)
  - `crates/calc-xll-host/src/callbacks.rs:360-416` (`sheet_callback`)
  - `crates/calc-xll-host/src/invoke.rs:600-626` (`marshal_argument` for `Oper12Reference`)
- **Problem:** Excel-DNA converts every `XL_SREF` (`[ExcelArgument(AllowReference = true)]` `U` arguments on the caller's sheet and `xlfCaller`) into an `ExcelReference` via `GetCurrentSheetId12()` (`XlCallImpl.cs:136-181`: `xlfCaller` -> `xlSheetNm(SRef)` -> `xlSheetId(name)`). Three bugs affect our side:
  1. `callbacks.rs:384` matches `XL_SHEET_ID`'s string argument with `n.eq_ignore_ascii_case(&name)` against `[Book]Sheet` entries in `state.sheet_names`, failing on **unqualified** sheet names (`xlSheetId("Sheet1")`, documented to resolve in the active workbook) and failing on **non-ASCII Unicode** sheet names with case differences (instead of `calc_value::fold_workbook_name`).
  2. `invoke.rs:608` downgrades single-area `U` references on `current_sheet` from `XL_REF` to `XL_SREF` even when `state.sheet_names` has no entry for `area.sheet()` (e.g., standalone `XllHost` usage as in `crates/calc-xll-host/tests/exceldna_linux.rs:84-85`). `xlSheetNm(SRef)` then returns `xlretFailed` (`32`), Excel-DNA sets `SheetId = 0`, and `xlCoerce` fails in `from_oper` (`value.rs:328-330`) with `"unknown XLL sheet identity"`.
  3. `SheetMap::decode` (`value.rs:18-22`) linearly scans `BTreeMap<SheetId, usize>` (`O(S)`) on every `XL_REF` callback/return even though handles are sequential `1..=N`.
- **Concrete change:** Add a `by_handle: Vec<SheetId>` reverse index to `SheetMap` for `O(1)` `decode`; match `XL_SHEET_ID(str)` with `calc_value::fold_workbook_name` on both `[Book]Sheet` and unqualified `Sheet` (resolved in `selected`'s workbook); emit `XL_SREF` in `invoke.rs:608` only when `state.sheet_names` binds `area.sheet()`, otherwise keeping `XL_REF` with its `IDSHEET` intact.
- **Expected gain:** Reliable `ExcelReference` / `[AllowReference = true]` / `xlSheetId` behaviour across Unicode sheet names, unqualified sheet names, and shell-free `XllHost` embedders, plus `O(1)` sheet-handle decoding.
- **Proving test:** `SheetMap` 1,000-sheet `O(1)` round-trip unit test + `calc-xll-host` tests covering `xlSheetId("Sheet1")`, `xlSheetId("[Book1]données")` against `"[Book1]Données"`, and a `U`-typed UDF running `GetCurrentSheetId12` + `xlCoerce` both with and without `set_sheet`.

### 4.3 Rank 3 — Bind `SetExcel12EntryPt` and support embedded non-DNA-Calc host executables (`HOSTING_API.md`)
- **Child bead:** **`dc-xiqbe.3`** (linked to `dc-oiypi` and `dc-tulby`)
- **Our files:**
  - `crates/calc-xll-host/src/sys/windows.rs:386-389` (`Module::bind_host`)
  - `crates/calc-xll-host/src/sys/unix.rs:199-214` (`Module::bind_host`)
  - `platform/calc-xll-shim/src/bridge.rs:34-63`
- **Problem:** On Windows, `Module::bind_host` is a no-op and `calc-xll-shim` (`XLCALL32.DLL`) calls `GetModuleHandleW(NULL)` + `GetProcAddress("MdCallBack12")` on **every** `Excel12v` call (`bridge.rs:50-51`). When DNA Calc is embedded as a library (`dnacalc.dll` / `calc-hosting-native` per `HOSTING_API.md`) inside `python.exe`, `dotnet.exe`, or a `cargo test` runner, `GetModuleHandleW(NULL)` is the host executable and **does not export `MdCallBack12`**, so both Excel-DNA `.xll`s and `XLCALL32.DLL`-linked C/C++ `.xll`s fail every callback! Meanwhile on Unix (`sys/unix.rs:202`), `bind_host` requires `DnaCalcBindMdCallBack12` even when an Excel-DNA native host already exports the standard Excel 2010 SDK symbol `SetExcel12EntryPt` (`addin.cpp:216-224`, `XlCallImpl.cs:97-107`).
- **Concrete change:** Have `Module::bind_host` on both Windows and Unix bind via `DnaCalcBindMdCallBack12` and/or `SetExcel12EntryPt` (passing `md_callback12` before `xlAutoOpen`); add an `AtomicUsize` cached callback slot + exported setter (`DnaCalcSetShimCallback12`) in `calc-xll-shim` populated by `XllHost` when `XLCALL32.DLL` is present in-process (falling back once to `GetModuleHandleW(NULL)` + `GetProcAddress("MdCallBack12")`).
- **Expected gain:** Unmodified Excel-DNA `.xll`s and `XLCALL32`-linked `.xll`s work inside `python.exe`, `dotnet.exe`, C/Rust embedders, and `cargo test` binaries (`HOSTING_API.md`); Linux Excel-DNA (`dc-viod1`) can use `SetExcel12EntryPt` directly; and `XLCALL32.DLL` drops two Win32 loader calls per callback.
- **Proving test:** Portable XLL fixture exporting only `SetExcel12EntryPt` (no `DnaCalcBindMdCallBack12` and no `MdCallBack12` on the test runner executable) loaded and evaluated through `XllHost` on Linux and Windows, plus a `calc-xll-shim` unit/integration test exercising `DnaCalcSetShimCallback12` and pointer caching.

### 4.4 Rank 4 — Reuse thread-local bump `Arena`, cache `xlAutoFree12`, and persist `$` worker-thread state
- **Child bead:** **`dc-xiqbe.4`**
- **Our files:**
  - `crates/calc-xll-abi/src/value.rs:28-192` (`Arena`)
  - `crates/calc-xll-host/src/native.rs:101-130` (`Module`, `Registration`, `State`)
  - `crates/calc-xll-host/src/invoke.rs:174-225, 441-453` and `src/call.rs:455-462`
  - `crates/calc-xll-host/src/worker.rs:168-268` (`submit`)
- **Problem:** Compared with Excel-DNA's zero-alloc scalar/string `[ThreadStatic] XlMarshalContext` (§3.3), our call and worker hot paths repeat heavy work on every UDF evaluation:
  1. `worker::submit` (`worker.rs:175-247`) clones `RegistrationInfo` (including all help strings), clones `sheets` and `sheet_names` (`BTreeMap`s), and on the worker thread calls `Module::loaded` **twice** (`GetModuleHandleExW` + 64 KiB `GetModuleFileNameW` on Windows; `dlopen(RTLD_NOLOAD)` + `dlinfo` on Linux), allocates a fresh `State` (5 `BTreeMap`s), and rebuilds `libffi::middle::Cif` from scratch — even though `owned_pending` (`worker.rs:196`) already pins both `Module`s on the owner!
  2. `invoke.rs:442` and `call.rs:457` call `GetProcAddress`/`dlsym("xlAutoFree12")` on **every** `xlbitDLLFree` return.
  3. `Arena` (`value.rs:28-192`) allocates individual `Box` slices per `XlOper12`, string (twice in `Arena::text`), `i16`, and `i32` on every invocation.
- **Concrete change:** Convert `Arena` to paged/bump chunks with `reset()` and keep a thread-local scratch `Arena` for stack-scoped invocation inputs (taking a fresh scratch arena on re-entrant `xlUDF` frames, and keeping standalone `Arena`s for `CallbackAllocation`s retained until `xlFree`); resolve `auto_free12: Option<usize>` once on `Module` at load time; share `Arc<SheetSnapshot>` and `Arc` call metadata with `$` workers, caching `Cif` and reusable worker `State` in worker thread-local storage without per-call `Module::loaded` syscalls.
- **Expected gain:** Zero steady-state heap allocations for scalar/string XLL inputs, zero per-return `dlsym`/`GetProcAddress` calls on `DLL_FREE`, and removal of 2 OS loader syscalls + `Cif` rebuilds + `BTreeMap`/string clones on every `$` multi-threaded cell evaluation.
- **Proving test:** Existing 289-case ownership/unaligned/`MyRetainPool` suite + new nested re-entrant `xlUDF` `DLL_FREE` test and 10,000-call multi-threaded `$` worker stress test asserting zero leaked `live_callback_allocations()` and zero per-call `Module::loaded` invocations.

### 4.5 Rank 5 — Replace `AddinHost.floors` with `RegistrationInfo.origin` and drop redundant `callables()` rebuild
- **Child bead:** **`dc-xiqbe.5`**
- **Our files:**
  - `crates/calc-addin-host/src/host.rs:27-43, 178-238, 395-412` (`AddinHost`)
- **Problem:**
  1. `AddinHost` tracks XLL ownership via `floors: Vec<u64>` (`floor[i] < r.id <= floor[i + 1]`, `host.rs:34-36, 218-237`). Whenever XLL A registers functions *after* XLL B loads — e.g. Excel-DNA's `ExcelAsyncUtil.QueueAsMacro(() => ExcelIntegration.RegisterMethods(...))`, dynamic command-time `xlfRegister`, or `AddinHost::settle` when two add-ins load before settling — XLL A's late registrations receive `r.id > floor[B]` and are **misattributed to XLL B**! Unloading XLL B also shifts `floors` ceilings. Yet `RegistrationInfo` in `calc-xll-host` already records `pub origin: PathBuf` (`native.rs:54`, set from `frame.module.path` at `callbacks.rs:1360`).
  2. `AddinHost::load_js_addin` (`host.rs:409`) builds and clones the entire `CallableTable` across all XLLs (up to 10,000 `Rc<XllFunction>`s), VBA projects, and `.xlam`s just to check for name collisions, then discards it immediately.
- **Concrete change:** Delete `floors: Vec<u64>` from `AddinHost` and group `AddinHost::xll_functions()` directly by canonicalized `r.origin` matching each loaded XLL in `r.id` order; replace the throwaway full `self.callables()?` clone in `load_js_addin` with a lightweight name-collision check.
- **Expected gain:** Exact XLL function attribution under deferred `QueueAsMacro` / command / `settle` registrations and out-of-order unloads, simpler `AddinHost` state, and `O(|new_js_udfs|)` instead of `O(|all_loaded_udfs|)` collision checking.
- **Proving test:** Portable test in `crates/calc-addin-host/tests/` loading XLLs A and B, invoking a command macro in A (`host.run("RegisterLateInA", &[])`) that calls `xlfRegister` after B is loaded, and verifying `host.xll_functions()` attributes the new UDF to A (not B) both before and after unloading B.
