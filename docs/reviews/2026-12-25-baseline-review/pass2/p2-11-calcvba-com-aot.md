# Pass 2 Deep Correctness & Systems Audit — Slice P2-11 (CalcVBA COM Interop & Native AOT/COMHost)

**Scope Audited:**
- `CalcVBA/crates/calcvba-com/src/` (`windows_*`, `late_dispatch.rs`, `runtime_state.rs`, `automation/*`, `typed_slots/*`)
- `CalcVBA/crates/calcvba-comhost/src/` (`lib.rs`, `error_info.rs`)
- `CalcVBA/crates/calcvba-native-template/src/` (`server.rs`, `com_library.rs`, `lib.rs`, `classes.rs`, `values.rs`, `linux/*`, `exe_main.rs`, `com_exe_main.rs`)
- `CalcVBA/crates/calcvba-pe/src/` (`lib.rs`, `image.rs`, `elf.rs`, `manifest.rs`)
- `CalcVBA/crates/calcvba-aot/src/lib.rs`
- `CalcVBA/crates/calcvba-build/src/` (`oleaut_typelib.rs`, `native*.rs`, `com_descriptor.rs`, `idl.rs`, `lib.rs`)

**Summary Counts:**
- **CRITICAL:** 7
- **HIGH:** 8
- **MEDIUM:** 7
- **LOW:** 2
- **Total:** 24 verified findings

> **Pass 1 Calibration Notes:**
> - `calcvba-com/src/windows_variant.rs`: Pass 1 flagged "90 `unwrap`/`expect`s"; direct inspection shows `mod tests` begins at line `2287`, leaving only **2** production `.expect()` calls (`:375`, `:1297`) plus **1** production OOM `assert!` (`:357`). However, direct audit uncovered a **CRITICAL** temporary-`ObjectRef` UAF in `put_typed_safe_array_element` (`:1758-1767`).
> - `calcvba-com/Cargo.toml:22`: uses `libffi = "5.1.0"`, where `Cif::call::<R>` pads small integer return buffers to `max(size_of::<R>(), size_of::<ffi_arg>())`, so `call_via_libffi_with_last_error` (`windows_ffi_bridge.rs:220-223`) does **not** suffer from the legacy `libffi-rs < 4` stack buffer overflow.
> - `calcvba-native-template/src/values.rs:13-26` & `linux/values.rs:11-20`: helper exports (`cvb_*`) are guarded by `boundary(...)` (`catch_unwind`), whereas `server.rs` (all 12 `extern "system"` COM vtable functions) and `calcvba-comhost/src/lib.rs` (all 10 `extern "system"` COM exports/vtable functions) have **zero** `catch_unwind` protection.

---

## CRITICAL Findings

### 1. [CRITICAL] `!Send` `Rc<dyn Fn>` Dropped on Foreign COM Thread + Double-Free on Refcount Underflow in Event Sink (`CalcVBA/crates/calcvba-com/src/windows_connection_point.rs:113-122, 326-334`)

- **Failure Mechanism:**
  1. `WindowsDispatchEventSink` embeds `synchronous: Option<SynchronousEventSinkConfig>` (`windows_connection_point.rs:115`), whose `callback` field is `Rc<dyn Fn(&[SynchronousEventArgument]) -> Result<(), i32>>` (`windows_connection_point/synchronous.rs:22-27`) — explicitly `!Send` and `!Sync`, capturing non-atomic `Rc`/`RefCell` VBA host state.
  2. `windows_dispatch_event_sink_invoke` (`:443`) explicitly anticipates calls from foreign threads (`(*sink).owner_thread != std::thread::current().id()`), returning `RPC_E_WRONG_THREAD`. However, `windows_dispatch_event_sink_release` (`:326-334`) has **no thread-affinity check**: if an MTA/free-threaded COM source or marshaler proxy releases the last reference on a foreign thread, `drop(Box::from_raw(sink))` runs on that foreign thread, concurrently decrementing non-atomic `Rc` strong counts shared with the owning VBA thread and executing `!Send` closure destructors off-thread (**data race / UB / UAF**).
  3. Additionally, both `windows_dispatch_event_sink_release` (`:328-332`) and `windows_single_i32_source_event_sink_release` (`:675-679`) compute:
     ```rust
     let prev = (*sink).ref_count.fetch_sub(1, Ordering::AcqRel);
     let next = prev.saturating_sub(1);
     if next == 0 {
         drop(Box::from_raw(sink));
     }
     ```
     If `prev == 0` (erroneous extra `Release()`), `prev.saturating_sub(1)` evaluates to `0`, executing `Box::from_raw(sink)` a **second time** (**guaranteed double-free**).
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_connection_point.rs:113-122`, `:326-334`, `:673-681`; `CalcVBA/crates/calcvba-com/src/windows_connection_point/synchronous.rs:22-27`.
- **Minimal Fix:**
  - Trigger teardown strictly when `prev == 1` (never `prev.saturating_sub(1) == 0`); if `prev == 0`, return `0` without freeing.
  - For synchronous sinks, store the `SynchronousEventSinkConfig` in a thread-local slab on `owner_thread` keyed by a `u64` token (or wrap in an owner-thread-checked deferral channel using `OwnerTerminationChannel` / STA drop queue) so `WindowsDispatchEventSink` itself holds only `Send + Sync` fields and foreign-thread `Release()` never touches `Rc`.

---

### 2. [CRITICAL] Unsound `unsafe impl Sync` and Residual Foreign-Thread Drop UB in `ComEventCallbackValue` (`W1-com-007`) (`CalcVBA/crates/calcvba-com/src/runtime_state.rs:315-355`)

- **Failure Mechanism:**
  1. **Refuted `SAFETY` comment on `unsafe impl Sync` (`runtime_state.rs:352-355`):** The safety comment claims *"shared references only expose read access to the owned VARIANT (`variant()`/`to_com_value` never mutate), so concurrent shared reads cannot race."* This is **false**. `ComEventCallbackValue::variant(&self) -> &Variant` (`:326-328`) exposes `&Variant`. Through `&Variant`, completely safe code on two threads can call `cb.variant().as_object_ref().unwrap().project_field_set(...)` or `.set_local_state(...)`, both of which take `&self` and call `RefCell::borrow_mut()` on `CompatObjectBase::fields` / `local_state` (`CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1584-1597`). Concurrent `RefCell` access across threads is **immediate UB / data race**.
  2. **Residual `Send` UB after owner expiry (`runtime_state.rs:336-351` + `calcvba-runtime/src/object_ref.rs:1559-1574`):** Although `compat_release` in `object_ref.rs:1559-1570` now routes foreign-thread drops of `CompatObjectBase` to `OwnerTerminationChannel::pending_drops` *while* `ch.alive` is true, when the `RuntimeObjectOwner` has already expired (`!ch.alive` or `channel.upgrade().is_none()`), line `1573` falls through to `free_compat_box_on_owner_thread(owner)` **on the foreign thread**. That drops `CompatObjectBase`'s `local_state: RefCell<Option<Rc<dyn Any>>>` and `invoker: Weak<RefCell<dyn MemberInvoker>>` off-thread while the owning thread may still hold the strong `Rc` (e.g., `SESSION_INVOKER` in `calcvba-comhost` or `Server.invoker` in `com_library.rs`), causing a **non-atomic `Rc`/`Weak` refcount data race (UB)**.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/runtime_state.rs:314-355`; `CalcVBA/crates/calcvba-runtime/src/object_ref.rs:1559-1574`, `:1579-1598`.
- **Minimal Fix:**
  - Remove `unsafe impl Sync for ComEventCallbackValue` (access is already serialized behind `Mutex<WindowsComClientState>`).
  - For `Send`, either restrict `ComEventCallbackValue` to non-project-object carriers (converting `ObjectRef` to an opaque token/raw dispatch handle before sending across threads) or make `CompatObjectBase::invoker` / `local_state` leak/skip non-`Send` drops when `!on_owner_thread && !owner_alive` instead of running `free_compat_box_on_owner_thread` on a foreign thread.

---

### 3. [CRITICAL] Use-After-Free of Temporary `ObjectRef` in `put_typed_safe_array_element` (`VT_UNKNOWN`) (`CalcVBA/crates/calcvba-com/src/windows_variant.rs:1758-1767`)

- **Failure Mechanism:**
  In `put_typed_safe_array_element` for `VT_UNKNOWN_VALUE`:
  ```rust
  let unknown = object
      .query_iunknown()
      .raw_iunknown()
      .cast::<core::ffi::c_void>();
  SafeArrayPutElement(psa.cast_const(), indices.as_ptr(), unknown.cast_const())
  ```
  `object.query_iunknown()` returns a newly owned temporary `ObjectRef` holding the `QueryInterface(IID_IUnknown)` reference. `.raw_iunknown()` extracts a raw pointer from that temporary, and the temporary `ObjectRef` is **immediately dropped at the semicolon on line 1765**, calling `IUnknown::Release()` *before* `SafeArrayPutElement` executes on line 1766. For any COM object returning a tear-off `IUnknown`, wrapper, or secondary-interface identity whose only reference was that `QueryInterface` call, `unknown` is dangling when `SafeArrayPutElement` invokes `AddRef()` through its vtable (**Use-After-Free / Access Violation**).
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_variant.rs:1758-1767`.
- **Minimal Fix:** Bind the `ObjectRef` in a local variable so it outlives `SafeArrayPutElement`:
  ```rust
  let queried = object.query_iunknown();
  let unknown = queried.raw_iunknown().cast::<core::ffi::c_void>();
  SafeArrayPutElement(psa.cast_const(), indices.as_ptr(), unknown.cast_const())
  ```

---

### 4. [CRITICAL] Misaligned `*mut VARIANT` and `[out, retval]` Pointers Passed to `DispCallFunc` (`CalcVBA/crates/calcvba-com/src/automation/early.rs:511, 514, 575-588`)

- **Failure Mechanism:**
  `call_vtable` allocates both the `[out, retval]` cell and the argument frame with **1-byte alignment**:
  ```rust
  let mut result = [0u8; WIRE_SIZE];                          // align = 1!
  let mut cells: Vec<[u8; WIRE_SIZE]> = Vec::with_capacity(...); // align = 1!
  ```
  It then casts `result.as_mut_ptr()` (and `result.as_mut_ptr().add(8)`) as `*mut VARIANT` / `*mut DECIMAL` / `*mut f64` / `*mut *mut c_void`, and casts every `cell.as_mut_ptr().cast::<VARIANT>()` into `pointers: Vec<*mut VARIANT>` (`:576-588`) passed to `oleaut32!DispCallFunc` (`:597-606`). `VARIANT` requires `align_of::<VARIANT>() == 8` on x64 (`4` on x86). Rust is free to place `result` at an unaligned stack address and allocate `Vec<[u8; WIRE_SIZE]>` at 1-byte alignment. Any COM callee (including CalcVBA's own compiled COM servers, Rust/C++ servers using `&mut VARIANT`, or SSE/atomic instructions) dereferencing these misaligned pointers triggers **immediate UB / alignment fault**. (Contrast with `late_dispatch.rs:52-54` and `com_library.rs:438-440`, which properly use `#[repr(C, align(8))]`.)
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/automation/early.rs:511`, `:514`, `:575-588`.
- **Minimal Fix:** Define `#[repr(C, align(8))] struct WireCell([u8; WIRE_SIZE]);` (or use `VARIANT` directly) for both `result` and `cells: Vec<WireCell>`.

---

### 5. [CRITICAL] Type Confusion UB, Missing Thread Check, Uncaught Panic & Broken Named-Arg Mapping in `automation/events.rs` (`CalcVBA/crates/calcvba-com/src/automation/events.rs:128-219`)

- **Failure Mechanism:**
  1. **Type confusion UB (`:182-199`):** `sink_invoke` casts each incoming foreign COM `VARIANT` in `params.rgvarg` directly to `&calcvba_runtime::Variant` (`&*params.rgvarg.add(index).cast::<Variant>()`) and calls `cell.clone()` after checking only `VarType::from_u16(vt).is_none()`. However, `VarType::from_u16` returns `Some` for `VT_RECORD` (`0x0024`) and `VT_ARRAY | VT_RECORD` (`0x2024`). A foreign COM `VARIANT` carrying `VT_RECORD` stores an `IRecordInfo*` in bytes `16..24`, and `VT_ARRAY | VT_RECORD` stores `NULL` in bytes `16..24` — whereas CalcVBA's internal `Variant` layout expects a runtime `VbaRecord` / `Arc<VbaRecordLayout>` pointer in bytes `16..24`. Calling `cell.clone()` on a foreign record/record-array `VARIANT` dereferences a foreign COM pointer or `NULL` as a Rust `Arc`/`VbaRecord` (**immediate UB / crash**).
  2. **Missing `catch_unwind` before `deliver` (`:139-201`):** `catch_unwind` only wraps `deliver(...)` at `:202`; panics during `cell.clone()` (e.g., OOM in `SafeArray`/`BStr` cloning) or `Vec` allocation unwind across `extern "system" fn sink_invoke` and abort the host process.
  3. **Missing thread-affinity check (`:128-219`):** Unlike `windows_connection_point.rs:443`, `EventSink` records no `owner_thread` and never checks `GetCurrentThreadId()`/`thread::current().id()` before calling `calcvba_runtime::events::deliver`, executing VBA event dispatch and dropping `args` on arbitrary foreign COM threads.
  4. **Broken named+positional argument mapping (`:159-175`):** Loop 1 unconditionally pre-fills `slots[0..total - named]` with positional indices before reading `rgdispidNamedArgs`. Any mixed call where a named argument targets a parameter index `< total - named` hits `slot.replace(entry).is_some()` and falsely fails with `DISP_E_PARAMNOTFOUND`.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/automation/events.rs:26-31`, `:86-96`, `:128-219`.
- **Minimal Fix:**
  - Wrap the entire body of `sink_invoke` in `catch_unwind`, validate `this` non-null and `owner_thread == std::thread::current().id()` (returning `RPC_E_WRONG_THREAD`), and use `Variant::adopt_automation_cell` / `automation_variant_to_runtime_variant` (or reject `VT_RECORD` / `VT_ARRAY | VT_RECORD` with error 458) instead of casting raw foreign `VARIANT` to `&Variant`.
  - Populate named `slots` *first*, then fill remaining `None` slots with positional arguments (matching `windows_connection_point.rs:394-420`). Guard `sink_release` against `prev == 0` underflow.

---

### 6. [CRITICAL] `ComExe` Drops `classes` Before `CoUninitialize()` (Shutdown/Error UAF) & Arbitrary Pointer Free via `WM_APP + 27` (`CalcVBA/crates/calcvba-native-template/src/server.rs:25, 174-180, 394-512`)

- **Failure Mechanism:**
  1. **Lifetime / Drop-Order UAF (`server.rs:394, 409, 460-512`):** In `server::run()`, `_apartment` (`Drop` calls `CoUninitialize()`) is declared at `:394`, while `classes: Vec<Box<Class>>` is declared at `:409`. Every `ClassFactory` (`:465`) and `Object` (`:330, :333`) holds raw pointers `class: *const Class` and `table: class.table.as_ptr()` pointing directly into `classes`. On normal exit OR any early `?` error (`:480`, `:483`, `:491`, `:505`, `:506`), Rust drops locals in reverse declaration order: **`classes` is freed BEFORE `_apartment` (`CoUninitialize()`) runs!** When `CoUninitialize()` disconnects remaining COM stubs/proxies and invokes `IUnknown::Release()` on live `ClassFactory` or `Object` instances, `release` (`:174`) dereferences `(*(*this).class).owner` and `dispose` (`:157-158`) calls `((*object.class).release)(...)` through freed memory (**Use-After-Free / code execution**).
  2. **Arbitrary pointer free / RCE via `DISPOSE` (`server.rs:25, 178, 496-497`):** `release()` posts `PostThreadMessageW(owner, WM_APP + 27, this as usize, 0)` and **ignores the return value** (and Win32 silently drops `PostThreadMessageW` messages whenever the thread enters any modal loop such as a message box or OLE dialog, leaking `Object` and hanging `CoReleaseServerProcess`). Worse, the message loop (`:496-497`) blindly executes:
     ```rust
     if message.message == DISPOSE {
         dispose(message.wParam as *mut Object);
     }
     ```
     Any process on the same desktop/window station (or accidental internal `WM_APP + 27` message) can post `WM_APP + 27` with an attacker-controlled `wParam`, causing `Box::from_raw(wParam)` and an indirect function call `((*object.class).release)(...)` (**arbitrary free & control-flow hijack**).
- **Code Reference:** `CalcVBA/crates/calcvba-native-template/src/server.rs:25`, `:152-183`, `:394-512`.
- **Minimal Fix:**
  - Declare `classes` *before* `_apartment` (or explicitly `drop(_apartment)` before `classes` drops) so `CoUninitialize()` completes while `classes` and its vtables are still alive.
  - Replace `PostThreadMessageW(owner, DISPOSE, this as usize, 0)` with a hidden message-only window (`HWND_MESSAGE`) + an internal `Mutex<Vec<*mut Object>>` queue notified by `PostMessageW(hwnd, DISPOSE, 0, 0)` so foreign messages can never forge `Object` pointers and modal loops cannot drop disposal notifications.

---

### 7. [CRITICAL] Raw `VT_UNKNOWN` Stored as `native_dispatch` Without `QI(IID_IDispatch)` Causes OOB Vtable Jump (`CalcVBA/crates/calcvba-com/src/windows_vtable.rs:1354-1398`)

- **Failure Mechanism:**
  In `decode_out_cell`, when a dual vtable method returns an `[out, retval] VARIANT*` containing `VT_UNKNOWN` (`:1354-1398`), the code reads `punkVal`, calls `add_ref_dispatch(object_ptr.cast::<RawIDispatch>())`, and hands the raw `IUnknown*` directly to `bind_dispatch_result` **without calling `QueryInterface(IID_IDispatch)`** (acknowledged in the comment at `:1362-1373`). `bind_native_runtime_object_result_shared` stores that pointer in `binding.native_dispatch`. Any subsequent late-bound member access on the returned VBA `Object` invokes `IDispatch` vtable slots 3–6 (`GetTypeInfoCount`, `GetTypeInfo`, `GetIDsOfNames`, `Invoke`) on a 3-slot `IUnknown` vtable, reading garbage memory past the vtable end and jumping to it (**out-of-bounds vtable call / Access Violation / potential RCE**).
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_vtable.rs:1354-1398`.
- **Minimal Fix:** For `vt == VT_UNKNOWN`, `QueryInterface` for `IID_IDISPATCH` before storing `native_dispatch`; if `E_NOINTERFACE`, store `native_dispatch = 0` and retain only `native_unknown` (plus a non-dispatchable flag on `ComBinding`) so late-bound member calls return VBA error 438 instead of jumping off the end of an `IUnknown` vtable.

---

## HIGH Findings

### 8. [HIGH] `load_library` Caches `GetModuleHandleW` Without Incrementing Module Refcount (DLL Unload UAF) (`CalcVBA/crates/calcvba-com/src/windows_ffi_bridge.rs:332-343`)

- **Failure Mechanism:**
  On Windows, `load_library` first probes `GetModuleHandleW(wide.as_ptr())` (`:337`) and, if non-null, inserts the raw `HMODULE` into the permanent process-global `DLL_CACHE` (`:340`) **without incrementing the DLL's loader reference count**. Downstream `get_proc_address` (`:465`), `get_proc_address_ordinal` (`:481`), and `invoke_stdcall` all rely on `DLL_CACHE` keeping the module pinned in memory forever. If the host or an add-in temporarily loaded that DLL and later calls `FreeLibrary`, Windows unmaps the DLL while its stale `HMODULE` remains in `DLL_CACHE`; subsequent symbol resolution or calls jump into unmapped or reassigned memory (**Use-After-Free / SIGSEGV**).
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_ffi_bridge.rs:319-358`, `:463-493`.
- **Minimal Fix:** Remove the `GetModuleHandleW` shortcut (always call `LoadLibraryW`, which atomically increments the loader refcount of an already-loaded module) or use `GetModuleHandleExW(0, ...)` (without `UNCHANGED_REFCOUNT`) so `DLL_CACHE` owns a real loader reference.

---

### 9. [HIGH] Safe `pub fn invoke_stdcall` Executes Arbitrary Addresses; Non-Windows `i64` Fn-Ptr Dispatch Corrupts 32-Bit/Narrow-Return ABIs (`CalcVBA/crates/calcvba-com/src/windows_ffi_bridge.rs:498-522, 810-873, 931-975`)

- **Failure Mechanism:**
  1. **Unsound safe API (`:498`, `:516`, `:810`):** `invoke_stdcall` and `invoke_stdcall_with_last_error` are declared as **safe `pub fn`** taking an arbitrary `proc_addr: usize` and arbitrary `args: &[FfiArg]` and calling `proc_addr` via `libffi` or `transmute`. Safe Rust callers can cause arbitrary code execution / UB without `unsafe`.
  2. **Non-Windows `invoke_c_abi_raw` ABI unsoundness (`:810-873`):** On non-Windows targets, `invoke_stdcall` transmutes `proc_addr` to `unsafe extern "C" fn(i64, ...) -> i64` despite `libffi` already being linked in the same file (`PreparedNativeCall`).
     - Calling a C function returning `void`, `u8`, `i16`, or `i32` as `-> i64` reads the full 64-bit return register (`RAX`), whose upper 32/48/56 bits are **uninitialized/caller-garbage** per SysV AMD64 and AAPCS64 ABIs.
     - `raw_invoke_shape_error` (`:531-555`) does not reject 32-bit non-Windows targets (`i686`, `armv7`), where `extern "C" fn(i64, ...) -> i64` passes every argument as 8 bytes (two registers/stack slots) instead of 4, corrupting the entire argument frame and return register pair (`EDX:EAX`).
  3. **Zero-byte aggregate panic/UB (`:931-975`):** `PreparedNativeCall::aggregate_return_with_params` and `aggregate_from_args` construct `LibffiType::structure((0..bytes).map(|_| LibffiType::u8()))` without checking `bytes > 0`; a 0-element struct causes `ffi_prep_cif` to fail (`FFI_BAD_TYPEDEF`) and panic/UB in `libffi`.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_ffi_bridge.rs:498-555`, `:810-873`, `:931-975`.
- **Minimal Fix:** Mark `invoke_stdcall` and `invoke_stdcall_with_last_error` as `pub unsafe fn`, route non-Windows `invoke_stdcall` through `PreparedNativeCall` / `libffi` (eliminating `invoke_c_abi_raw` completely), and reject `bytes == 0` in `aggregate_return*`.

---

### 10. [HIGH] Nine Safe `pub fn`s Dereference Arbitrary Raw `*mut c_void` + Null `lprgelemdescparam` Dereference in `windows_typelib_loader.rs` (`CalcVBA/crates/calcvba-com/src/windows_typelib_loader.rs:2, 2284-4615`)

- **Failure Mechanism:**
  1. Module-level `#![allow(clippy::not_unsafe_ptr_arg_deref)]` (`:2`) silences warnings on **9 safe `pub fn`** APIs that immediately dereference caller-supplied `*mut c_void` as a COM `ITypeLib*` without even a null check:
     - `audit_typelib_shapes(ptlib: *mut c_void)` (`:2284`)
     - `enumerate_typelib_members(ptlib: *mut c_void)` (`:2831`)
     - `enumerate_typelib_members_for_coclass(ptlib: *mut c_void, ...)` (`:2885`)
     - `enumerate_typelib_members_for_interface(ptlib: *mut c_void, ...)` (`:2953`)
     - `enumerate_typelib_events(ptlib: *mut c_void)` (`:4098`)
     - `enumerate_typelib_events_for_coclass(ptlib: *mut c_void, ...)` (`:4148`)
     - `extract_coclass_prog_id(ptlib: *mut c_void)` (`:4475`)
     - `extract_coclass_prog_id_for_name(ptlib: *mut c_void, ...)` (`:4541`)
     - `build_metadata_blob_from_typelib(ptlib: *mut c_void, ...)` (`:4615`)
     Any safe caller passing a null, stale, or forged pointer causes immediate UB / Access Violation.
  2. In both `audit_typelib_shapes` (`:2358-2359`) and `read_member_descriptors` (`:3277-3278`), `for p in 0..cparams { let param_desc = &*fd.lprgelemdescparam.add(p as usize); }` dereferences `fd.lprgelemdescparam` with **no null check**; a corrupt/malicious `.tlb` with `cParams > 0` and `lprgelemdescParam == NULL` causes immediate null-pointer dereference UB.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_typelib_loader.rs:1-2`, `:2284`, `:2358-2359`, `:2831`, `:2885`, `:2953`, `:3277-3278`, `:4098`, `:4148`, `:4475`, `:4541`, `:4615`.
- **Minimal Fix:** Remove `#![allow(clippy::not_unsafe_ptr_arg_deref)]`, mark all raw-`ptlib` public functions `pub unsafe fn` (or wrap `ptlib` in an owned `TypeLibHandle` newtype), and guard `if cparams > 0 && fd.lprgelemdescparam.is_null()` before iterating parameters.

---

### 11. [HIGH] Missing `catch_unwind` Across All `extern "system"` Exports in `calcvba-comhost` (10 Fns) and `native-template/server.rs` (12 Fns), Plus UTF-8 Slice Panic & Null-`this` Deref (`CalcVBA/crates/calcvba-comhost/src/lib.rs:238-386, 692-708`; `CalcVBA/crates/calcvba-native-template/src/server.rs:128-352`)

- **Failure Mechanism:**
  1. **Zero `catch_unwind` in `calcvba-comhost/src/lib.rs`:** None of the 5 DLL exports (`DllMain`, `DllGetClassObject`, `DllCanUnloadNow`, `DllRegisterServer`, `DllUnregisterServer`) or 5 `IClassFactory` vtable functions (`factory_*`) catch panics. `factory_create_instance` executes full `Engine::prepare_image_session_bytes` + VBA `Class_Initialize` (`:366`); `DllUnregisterServer` calls `parse_guid_text` (`:692-708`), which checks byte lengths `parts[3].len() != 4 || parts[4].len() != 12` (`:695`) and then slices `&tail[index * 2..index * 2 + 2]` (`:707`) — if `.comserver.json` contains multi-byte UTF-8 characters summing to 4/12 bytes (e.g., `"€a"`), Rust **panics on a non-char boundary**, unwinding into `extern "system"` and **aborting the entire host process (e.g., Excel)**. Moreover, if a panic occurs inside `with_session` (`:429-463`) and is caught externally, `SESSION` stays permanently stuck in `SessionSlot::Running`.
  2. **Zero `catch_unwind`, missing `this.is_null()`, and refcount underflow panics in `native-template/src/server.rs`:** None of the 12 `extern "system"` vtable functions (`query`, `add`, `release`, `type_count`, `type_info`, `names`, `invoke`, `factory_query`, `factory_add`, `factory_release`, `factory_create`, `factory_lock`) catch panics or check `this.is_null()`. Both `release` (`:172`) and `factory_release` (`:287`) compute `fetch_sub(1, Ordering::AcqRel) - 1`, which **panics on integer underflow** in debug builds (aborting the COM server) and wraps to `u32::MAX` in release builds on an extra `Release()`.
- **Code Reference:** `CalcVBA/crates/calcvba-comhost/src/lib.rs:238-386`, `:429-463`, `:692-708`; `CalcVBA/crates/calcvba-native-template/src/server.rs:128-352`.
- **Minimal Fix:**
  - Wrap every `extern "system"` body in `std::panic::catch_unwind(AssertUnwindSafe(...))` returning `E_UNEXPECTED` (or `0` for `AddRef`/`Release`).
  - Use a drop guard in `with_session` to restore `SessionSlot` on unwind, and check `tail.is_ascii()` before slicing in `parse_guid_text`.
  - Check `this.is_null()` in `server.rs` vtable functions and guard `prev == 0` before subtracting `1` in `release`/`factory_release`.

---

### 12. [HIGH] Unvalidated `prog_id` Passed to `RegDeleteTreeW(HKCU, ...)` Can Wipe Entire `HKCU\Software\Classes` Hive (`CalcVBA/crates/calcvba-comhost/src/lib.rs:523-538`)

- **Failure Mechanism:**
  In `unregister_server()` (called by `DllUnregisterServer`):
  ```rust
  delete_tree(&format!("Software\\Classes\\{}", class.prog_id));
  ```
  `class.prog_id` is deserialized directly from the sidecar `.comserver.json` file (`:401-402`) with **zero validation** (neither non-empty nor free of `\` path separators). If `class.prog_id` is empty (`""`), `unregister_server()` calls `RegDeleteTreeW(HKEY_CURRENT_USER, "Software\\Classes\\")` (`:668`), **recursively deleting the current user's entire per-user COM, ProgID, and file-association registry hive**. Similarly, an empty `prog_id` on an `IDTExtensibility2` class deletes `Software\Microsoft\Office\Excel\Addins\` (all Excel add-in registrations), and `cleanup_imported_interface_registration` (`:540-556`) unconditionally deletes `HKCU\Software\Classes\Interface\{iid}` without verifying `interface.iid` is a valid GUID.
- **Code Reference:** `CalcVBA/crates/calcvba-comhost/src/lib.rs:523-556`, `:666-670`.
- **Minimal Fix:** Validate before any registry write/delete that `class.prog_id` is non-empty, contains no `\`, `/`, or `\0` characters, and matches ProgID syntax (`[A-Za-z0-9._-]+`), and validate `class.clsid` and `interface.iid` via `parse_guid_text` before formatting registry subkeys.

---

### 13. [HIGH] Unchecked Refcount Underflows in `LockServer(FALSE)` / `Release()` Enable Premature DLL Unload UAF + Multi-STA `SESSION` Split (`CalcVBA/crates/calcvba-comhost/src/lib.rs:187-191, 325-341, 379-386`; `CalcVBA/crates/calcvba-native-template/src/com_library.rs:812-823, 871-878`)

- **Failure Mechanism:**
  1. **`LockServer(FALSE)` underflow (`comhost/src/lib.rs:379-386`, `com_library.rs:871-878`):** Both `factory_lock_server` and `factory_lock` execute `GLOBAL_REF_COUNT.fetch_sub(1, Ordering::AcqRel)` / `LIVE.fetch_sub(1, Ordering::AcqRel)` with no zero-floor check. An unmatched `LockServer(FALSE)` wraps the counter from `0` to `u32::MAX` / `usize::MAX`; if a single object or factory is subsequently created (or `LockServer(TRUE)` is called), the counter wraps back to `0` **while live COM objects/factories still exist**, causing `DllCanUnloadNow()` to return `S_OK` and allowing the host to `FreeLibrary`/`dlclose` the DLL while live vtable pointers still reference its code (**Use-After-Free / SIGSEGV**).
  2. **Premature decrement ordering (`comhost/src/lib.rs:336-338`):** `factory_release` decrements `GLOBAL_REF_COUNT` *before* `drop(Box::from_raw(factory))`, opening a window where `DllCanUnloadNow()` observes `0` while `factory_release` is still running `Box::drop` inside the DLL.
  3. **`com_library.rs:812-823` (`factory_release`):** `(*this).references.fetch_sub(1, Ordering::AcqRel) - 1` panics in debug / wraps in release on double-release, and `factory_query`/`factory_add`/`factory_release`/`factory_create` do not check `this.is_null()`.
  4. **Multi-STA split in `comhost` (`comhost/src/lib.rs:187-191, 488`):** `comhost` registers `ThreadingModel = "Apartment"` (`:488`), permitting activation on multiple STA threads in one process, and stores `SESSION` in a `thread_local!`. If an object created on STA thread A is invoked via `ComhostSessionInvoker` on thread B (if a caller bypasses COM marshaling), thread B initializes a brand-new `ProjectRuntimeSession` and feeds thread A's `ObjectRef` into thread B's session.
- **Code Reference:** `CalcVBA/crates/calcvba-comhost/src/lib.rs:187-191`, `:275-281`, `:325-341`, `:379-386`, `:488`; `CalcVBA/crates/calcvba-native-template/src/com_library.rs:812-823`, `:871-878`.
- **Minimal Fix:**
  - Use a `fetch_update` saturating decrement (`current.checked_sub(1)`) in `factory_lock_server` / `factory_lock` (tracking lock count separately or refusing underflow).
  - In `comhost/src/lib.rs:337-338`, drop `Box::from_raw(factory)` *before* decrementing `GLOBAL_REF_COUNT`.
  - Guard `prev == 0` and `this.is_null()` in `com_library.rs:factory_*`.

---

### 14. [HIGH] Legacy Event Sinks Lack `catch_unwind` and Leak `IDispatch` References on Argument Conversion Error (`CalcVBA/crates/calcvba-com/src/windows_connection_point.rs:429-504, 684-695`)

- **Failure Mechanism:**
  1. **Uncaught panics across `extern "system"` (`:429-504`, `:684-695`):** While `synchronous::invoke` wraps its callback in `catch_unwind`, the legacy `windows_dispatch_event_sink_invoke` path (`:482-503`) and `windows_single_i32_source_event_sink_changed` (`:684-695`) have **no `catch_unwind`**. A panic in `variant_to_com_value`, `alloc_bstr` OOM, `on_event`, or `map_event_arg_raw_indices` unwinds across `extern "system"` and aborts the host process. Furthermore, `windows_single_i32_source_event_sink_changed` holds no `EventInvokeLease` (if `on_event` unadvises and frees the sink, `changed` continues after freeing its own `this`).
  2. **COM `IDispatch` leak on error (`:482-501`):** In `windows_dispatch_event_sink_invoke`, `retain_dispatch_arg` AddRefs each object argument and pushes `WindowsEventArg::Dispatch(dispatch)` into `args: Vec<WindowsEventArg>`. `WindowsEventArg` (`:30-33`) has **no `Drop` impl**. If any later argument in the same event fails `variant_to_com_value` (`:491-498`) and returns `COM_DISP_E_TYPEMISMATCH`, `args` is dropped without calling `release_dispatch`, permanently leaking every previously retained `IDispatch*`.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_connection_point.rs:30-33`, `:429-504`, `:684-695`.
- **Minimal Fix:**
  - Wrap `windows_dispatch_event_sink_invoke` and `windows_single_i32_source_event_sink_changed` in `catch_unwind` (returning `E_FAIL` on panic) and hold a refcount lease in `changed`.
  - Release any already-retained `WindowsEventArg::Dispatch` pointers in `args` on early return (or wrap the pointer in an RAII guard until transferred to `on_event`).

---

### 15. [HIGH] Typed ByRef Variable Passed to `[in, out] VARIANT*` Silently Drops Writebacks and Skips `adopt` Validation (`CalcVBA/crates/calcvba-com/src/automation/early.rs:438-442, 621-663`)

- **Failure Mechanism:**
  In `automation/early.rs:438-442`, when a caller passes a typed ByRef variable (e.g. `Dim x As Long`, `reference` has `VT_BYREF | VT_I4`) to a COM vtable parameter declared as `[in, out] VARIANT*`:
  ```rust
  if vt == VT_VARIANT {
      temps.push(reference.clone_reference());
      slots.push(Slot::Temp(vt, temps.len() - 1));
      continue;
  }
  ```
  `temps[idx]` holds a `VT_BYREF | VT_I4` `Variant`, and `DispCallFunc` passes `&mut temps[idx]` as `VARIANT*` to the COM callee — **without pushing `(idx, reference)` onto `writebacks`**.
  1. If a COM server updates its `[in, out] VARIANT*` using standard COM idioms (`VariantClear(pVar); VariantCopy(pVar, &newVal);`), `VariantClear` clears the outer `VT_BYREF` variant to `VT_EMPTY` without touching `x`, writes `newVal` into `temps[idx]`, and then `drop(temps)` at `:663` silently discards `newVal` — **silent data loss** of the ByRef mutation.
  2. Even worse, if the COM callee writes an Automation type that CalcVBA's `Variant` cannot represent directly (e.g., `VT_ARRAY | VT_RECORD` with null tail, `VT_RECORD`, or `VT_LPWSTR`) directly into `temps[idx]`, `drop(temps)` at `:663` runs `calcvba_runtime::Variant::drop` directly on raw unvalidated COM bytes without `adopt()` / `VariantClear`.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/automation/early.rs:438-442`, `:620-663`; also `CalcVBA/crates/calcvba-com/src/automation.rs:73-108` (`recover_written_byref_variant` only checks `VT_ARRAY | VT_RECORD` and does not validate other raw COM types written into direct `VT_BYREF | VT_VARIANT` cells).
- **Minimal Fix:** For `vt == VT_VARIANT` on a typed `ArgValue::Reference`, either record a writeback entry (comparing whether `temps[idx]` is still the original `VT_BYREF` or was replaced by the callee, and validating/adopting via `adopt` + `write_back`) or clear `temps[idx]` via `VariantClear` on unrecognized tags before dropping.

---

## MEDIUM Findings

### 16. [MEDIUM] COM `ITypeLib` Leaks on `?` and `BSTR` Leaks on Null Function Name in `windows_typelib_loader.rs` (`CalcVBA/crates/calcvba-com/src/windows_typelib_loader.rs:2461-2491, 3234-3239`)

- **Failure Mechanism:**
  1. In `resolve_typelib_identity_from_registry` (`:2461-2491`), both the registry path (`:2461-2472`) and the importlib path (`:2478-2489`) load `ptlib` and immediately call `extract_typelib_identity(ptlib, request)?` **before** calling `((*vtbl).release)(ptlib)`. If `ITypeLib::GetLibAttr` fails, `?` returns early and **leaks the `ITypeLib` COM object** (keeping the `.tlb`/DLL file mapped).
  2. In `read_member_descriptors` (`:3226-3239`), if `GetNames` returns `name_count > 1` with `names[0].is_null()`, lines `3237-3238` release `pfuncdesc` and `continue` without freeing `names[1..name_count]`, leaking those `BSTR`s.
  3. (Minor, 16-bit only): `reg_query_default_string` (`:606`) uses `?` before `RegCloseKey(key)` (`:631`).
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_typelib_loader.rs:2461-2491`, `:3226-3239`, `:605-631`.
- **Minimal Fix:** Wrap `ptlib` in an RAII guard (`OwnedComInterface` or a `TypeLibGuard`) before calling `extract_typelib_identity`, and free `names[1..name_count]` on the `else` branch at `:3237`.

---

### 17. [MEDIUM] COM `SAFEARRAY` Leaks in `windows_vtable.rs` and `ITypeInfo` Leak in `native-template/server.rs` (`CalcVBA/crates/calcvba-com/src/windows_vtable.rs:943, 1424-1434`; `CalcVBA/crates/calcvba-native-template/src/server.rs:420-454`)

- **Failure Mechanism:**
  1. `marshal_inbound_safearray_param` (`windows_vtable.rs:943`) runs `let actual_element_vt = safearray_vartype(psa)?;` without clearing `cell: Box<VARIANT>` (unlike the error checks immediately above at `:925-930`, `:938-941` and below at `:948-953`), leaking the allocated Windows `SAFEARRAY` if `SafeArrayGetVartype` fails.
  2. `decode_out_cell` (`windows_vtable.rs:1416-1434`) owns a callee-transferred `SAFEARRAY*` in `OutCell::SafeArray`, but if `safearray_vartype(*cell)` fails (`:1424-1425`) or `actual_element_vt != element_vt` (`:1426-1434`), it returns `Err(...)` without calling `SafeArrayDestroy(*cell)`, leaking the returned `SAFEARRAY`.
  3. In `server.rs:420-454` (`load_info`), `ITypeLib::GetTypeInfoOfGuid` writes an owned `ITypeInfo*` into `type_info` at `:422`, and subsequent `entry(name)?` (`:438`), `guid(&metadata.clsid)?` (`:441`), `entry(&metadata.constructor)?` (`:447`), or `entry(&metadata.release)?` (`:450`) return early before `type_info` is wrapped in `Class` (`Drop`), leaking `type_info`.
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_vtable.rs:943`, `:1416-1434`; `CalcVBA/crates/calcvba-native-template/src/server.rs:419-454`.
- **Minimal Fix:** Clear `cell` via `VariantClear` on `safearray_vartype` failure at `:943`; destroy `*cell` via `SafeArrayDestroy` before returning errors at `:1424-1434`; wrap `type_info` in an RAII release guard immediately after `:423` in `server.rs`.

---

### 18. [MEDIUM] Unconditional `Box<TYPEDESC>` Leaks, Non-ByRef `SAFEARRAY` Double-Indirection, Null `ComPtr`, and UTF-8 Panic in `oleaut_typelib.rs` (`CalcVBA/crates/calcvba-build/src/oleaut_typelib.rs:144-146, 381-390, 494-500, 662-668, 791-840, 1100-1127`)

- **Failure Mechanism:**
  1. **Unconditional memory leak (`:791-840`):** `pointer_elemdesc` (`:798`) and `safearray_elemdesc` (`:815, :822`) allocate child `TYPEDESC` structs with `Box::into_raw(...)`, and `FuncDescBuilder` (`:522-526`) has no `Drop` implementation. `ICreateTypeInfo::AddFuncDesc` copies descriptors rather than taking ownership of Rust heap memory, so every ByRef parameter, `[out, retval]`, interface parameter, and `SAFEARRAY` parameter permanently leaks 1–2 heap allocations per build.
  2. **Wrong `SAFEARRAY` indirection (`:823-839`):** Both `if by_ref` and `else` in `safearray_elemdesc` wrap `VT_SAFEARRAY` in an outer `VT_PTR` (`VT_PTR -> VT_SAFEARRAY -> VT_VARIANT`). Non-ByRef `[in] SAFEARRAY(VARIANT)` should be `VT_SAFEARRAY -> VT_VARIANT` (no extra `VT_PTR`), otherwise the emitted `.tlb` declares `SAFEARRAY**` for a `[in]` `SAFEARRAY*` parameter, causing ABI mismatch with early-bound callers.
  3. **UTF-8 slice panic (`:1100-1127`):** `parse_guid` checks byte lengths `parts[3].len() != 4 || parts[4].len() != 12` (`:1103`) and slices `&parts[3][0..2]` / `&parts[4][index*2..index*2+2]` without checking `is_ascii()`, panicking on non-ASCII inputs.
  4. **Missing null checks & unchecked casts:** `CreateTypeLib2` (`:144-146`), `CreateTypeInfo` (`:381-388`), and `ComPtr::query_interface` (`:497-499`) never check `ptr.is_null()` after `check_hr` before `ComPtr::vtbl()` (`:489`) dereferences `self.ptr`; `FuncDescBuilder::new` (`:662, 667, 668`) narrows `params.len()` and `vtable_slot * size_of::<usize>()` via unchecked `as i16`.
- **Code Reference:** `CalcVBA/crates/calcvba-build/src/oleaut_typelib.rs:144-146`, `:381-390`, `:488-500`, `:522-526`, `:662-668`, `:791-840`, `:1100-1127`.
- **Minimal Fix:** Store owned child `Box<TYPEDESC>` allocations inside `FuncDescBuilder` (e.g., `owned_tdescs: Vec<Box<TYPEDESC>>`) so they are freed on drop; emit bare `VT_SAFEARRAY` when `!by_ref`; validate `is_ascii()` in `parse_guid`; check `!ptr.is_null()` before constructing `ComPtr`; use `i16::try_from` for `cParams`/`oVft`.

---

### 19. [MEDIUM] Unsynchronized `static mut MODULE_HANDLE` in `calcvba-comhost` (`CalcVBA/crates/calcvba-comhost/src/lib.rs:136, 240, 674`)

- **Failure Mechanism:**
  `static mut MODULE_HANDLE: HMODULE = ptr::null_mut();` is written in `DllMain` (`:240`) and read in `module_path()` (`:674`) without atomic synchronization under `#![allow(unsafe_op_in_unsafe_fn)]`. While Windows serializes `DLL_PROCESS_ATTACH` against ordinary exports, any re-entrant or concurrent read (or `GetModuleFileNameW(null, ...)` if `DllMain` was bypassed in test/embedded loading) accesses unsynchronized mutable global state and violates Rust 2024's anti-`static mut` safety hygiene.
- **Code Reference:** `CalcVBA/crates/calcvba-comhost/src/lib.rs:136`, `:238-243`, `:672-679`.
- **Minimal Fix:** Replace with `static MODULE_HANDLE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());` using `Ordering::Release` in `DllMain` and `Ordering::Acquire` in `module_path()`, and fail if `GetModuleFileNameW` returns `>= buffer.len() as u32` (truncated path).

---

### 20. [MEDIUM] Integer Overflow/Truncation, Unchecked PE Section Name Length, and `.eh_frame_hdr` Alignment Mismatch in `calcvba-pe` (`CalcVBA/crates/calcvba-pe/src/elf.rs:766, 777-789`; `CalcVBA/crates/calcvba-pe/src/lib.rs:444-496`)

- **Failure Mechanism:**
  1. **Unchecked `u32` overflow & truncation (`elf.rs:766`):** Inside `Writer::add_unwind`:
     ```rust
     .is_none_or(|last| last > layout.text_rva + program.text.len() as u32)
     ```
     `program.text.len() as u32` silently truncates if `>= 4 GiB`, and `layout.text_rva + ...` performs unchecked `u32` addition (panics in debug / wraps in release, falsely rejecting valid FDEs or accepting out-of-bounds FDEs).
  2. **Unchecked PE section name length (`pe/src/lib.rs:444-496`):** `Writer::add` accepts any `name: &str` without verifying `name.len() <= 8` (and ASCII), then `Writer::finish` executes:
     ```rust
     self.bytes[at..at + 40].fill(0);
     self.bytes[at..at + s.name.len()].copy_from_slice(s.name.as_bytes());
     ```
     Any section name longer than 8 bytes silently corrupts the `VirtualSize`/`VirtualAddress` header fields (or panics OOB if `> 40` bytes).
  3. **`.eh_frame_hdr` alignment mismatch (`elf.rs:777, 786-789`):** `add_unwind` pads to 4 bytes at `:777` to compute `header_addr`, then calls `self.relocate(header, &new, ...)` which pads to the template section's `sh_addralign`. If a linker emitted `.eh_frame_hdr` with `sh_addralign == 8`, `relocate` inserts 4 extra bytes and fails with `"unexpected unwind header alignment"`.
- **Code Reference:** `CalcVBA/crates/calcvba-pe/src/elf.rs:762-769`, `:777-789`; `CalcVBA/crates/calcvba-pe/src/lib.rs:444-471`, `:494-496`.
- **Minimal Fix:**
  - Replace `layout.text_rva + program.text.len() as u32` with `end(layout.text_rva, program.text.len())?`.
  - Enforce `name.len() <= 8 && name.is_ascii()` in `Writer::add`.
  - Read `sh_addralign` of `header` first and pass that alignment to `self.address(...)` at `elf.rs:777`.

---

### 21. [MEDIUM] Dangling Non-Null `DISPPARAMS` Pointers on Empty Calls & Incomplete 16-Byte Cell Comparison in `late_dispatch.rs` (`CalcVBA/crates/calcvba-com/src/late_dispatch.rs:90-97, 415-420, 433`; `CalcVBA/crates/calcvba-com/src/typed_slots/native_values.rs:706-711`)

- **Failure Mechanism:**
  1. **Dangling non-null pointers in `DispParams`/`DISPPARAMS` (`late_dispatch.rs:415-420`, `typed_slots/native_values.rs:706-711`):** Both pass `arguments.as_mut_ptr()` and `named.as_mut_ptr()` directly into `rgvarg` and `rgdispidNamedArgs` even when empty (unlike `automation.rs:349-358`, which explicitly substitutes `null_mut()`). An empty Rust `Vec` yields a dangling non-null aligned sentinel (`0x8`/`0x4`), which breaks C/C++ COM servers that validate `rgvarg != NULL` before checking `cArgs == 0`.
  2. **Incomplete change detection (`late_dispatch.rs:90-97, 433`):** After `Invoke`, `late_dispatch::invoke` skips ByRef writeback if `bits(&*cell) == before[index]`. First, `bits()` only inspects bytes `0..16` (omitting bytes `16..24` of 24-byte `VARIANT`s such as `VT_RECORD`). Second, if a COM callee frees a ByRef `BSTR` (or `SAFEARRAY`) and allocates a new string with different contents that the allocator places at the **same address**, `bits(&*cell) == before[index]` evaluates to `true`, skipping `values[index]` update and silently losing the callee's ByRef string mutation!
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/late_dispatch.rs:90-97`, `:415-420`, `:432-443`; `CalcVBA/crates/calcvba-com/src/typed_slots/native_values.rs:706-711`.
- **Minimal Fix:**
  - Pass `null_mut()` whenever `arguments.is_empty()` or `named.is_empty()`.
  - In `late_dispatch.rs:432-443`, always `adopt(cell)` for ByRef arguments (rather than skipping on bit-equality), since `cells` already owns independent clones of `values`.

---

### 22. [MEDIUM] Unchecked Null `metadata` Passed to `slice::from_raw_parts` & Missing `catch_unwind` in `cvb_com_can_unload` (`CalcVBA/crates/calcvba-native-template/src/com_library.rs:911, 952-962`)

- **Failure Mechanism:**
  1. In `cvb_com_class_object` (`com_library.rs:911`), `std::slice::from_raw_parts(metadata, len)` is called without checking `metadata.is_null()`. In Rust, passing a null pointer to `slice::from_raw_parts` is **immediate UB** even when `len == 0`.
  2. `cvb_com_can_unload` (`:952-962`) is a `pub unsafe extern "C" fn` export without `catch_unwind` (unlike `cvb_com_class_object` right above it); any panic in `super::owner::is_owner()` (TLS access during thread teardown) or `drain(context)` aborts the host process.
- **Code Reference:** `CalcVBA/crates/calcvba-native-template/src/com_library.rs:886-962`.
- **Minimal Fix:** Check `if metadata.is_null() { return E_POINTER; }` before `from_raw_parts`, and wrap `cvb_com_can_unload` in `catch_unwind(...).unwrap_or(S_FALSE)`.

---

## LOW Findings

### 23. [LOW] Unchecked Narrowing Casts (`as u32`) and 32-Bit `usize` Offset Arithmetic in `calcvba-pe` & `calcvba-aot` (`CalcVBA/crates/calcvba-pe/src/image.rs:29-66`, `lib.rs:173, 202, 486, 492`, `elf.rs:291-292, 719`; `CalcVBA/crates/calcvba-aot/src/lib.rs:175`)

- **Failure Mechanism:**
  - `calcvba-pe/src/lib.rs:173, 202, 486, 492` and `calcvba-aot/src/lib.rs:175` narrow lengths (`exports.len()`, `functions.len() * 12`, `entries.len() * 2`, `reloc.len()`, `function.bytes.len()`) via unchecked `as u32`, silently truncating PE directory sizes or unwind end offsets on pathological >4 GiB inputs.
  - `calcvba-pe/src/image.rs:30-64` (`pe + 4`, `pe + 24`, `optional + optional_size`, `table + count * 40`) and `calcvba-pe/src/elf.rs:291-292, 719` (`(2 + buckets + sym_data.len()) * 4`, `12 + count * 8`) use unchecked `usize` arithmetic that can wrap on 32-bit hosts parsing untrusted PE/ELF templates.
- **Code Reference:** `CalcVBA/crates/calcvba-pe/src/image.rs:29-66`; `CalcVBA/crates/calcvba-pe/src/lib.rs:173, 202, 486, 492`; `CalcVBA/crates/calcvba-pe/src/elf.rs:291-292, 719`; `CalcVBA/crates/calcvba-aot/src/lib.rs:175`.
- **Minimal Fix:** Replace unchecked `as u32` casts with `u32::try_from(...).map_err(...)?` and use `checked_add`/`checked_mul` for header-size calculations.

---

### 24. [LOW] OOM `assert!` Panic in `windows_variant::alloc_bstr` (`CalcVBA/crates/calcvba-com/src/windows_variant.rs:352-362`)

- **Failure Mechanism:**
  `alloc_bstr` calls `SysAllocStringByteLen` and executes `assert!(!result.is_null(), ...)` instead of returning `Result<BSTR, String>`. Under memory pressure or large VBA strings crossing the COM boundary, allocation failure panics instead of propagating VBA error 7 (Out of memory), and if triggered inside an unguarded `extern "system"` callback (e.g., Finding 14), aborts the host process. (Note: the two production `.expect()` calls at `:375` and `:1297` are invariant-backed by prior checks and non-triggerable.)
- **Code Reference:** `CalcVBA/crates/calcvba-com/src/windows_variant.rs:352-362`.
- **Minimal Fix:** Return `Result<windows_sys::core::BSTR, String>` from `alloc_bstr` and propagate null as an out-of-memory error.

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calcvba-comhost` -> `calcvba-runtime::class_dispatch` (Thread Affinity on Re-entry):**
   `calcvba-comhost/src/lib.rs:148-191` installs a thread-local `SESSION` (`ThreadingModel = "Apartment"`) and `ComhostSessionInvoker`. It assumes `CompatObjectBase`'s `IDispatch::Invoke` / dual vtable thunks in `calcvba-runtime/src/class_dispatch.rs` reject foreign-thread calls with `RPC_E_WRONG_THREAD` *before* calling `MemberInvoker::invoke_member`, so an `ObjectRef` created in Thread A's `ProjectRuntimeSession` can never be routed into Thread B's `SESSION`.
2. **`calcvba-com::automation` & `late_dispatch` -> `calcvba-automation::Variant` Layout & `adopt_automation_cell`:**
   `automation.rs:345`, `automation/early.rs:612, 670, 732`, `automation/events.rs:182`, and `late_dispatch.rs:54, 106` assume `size_of::<Variant>() == size_of::<VARIANT>() == WIRE_SIZE`, `align_of::<Variant>() == align_of::<VARIANT>()`, and that `Variant::adopt_automation_cell` safely rejects every COM `VARTYPE` not supported by `Variant::drop` (including `VT_BYREF`, `VT_RECORD`, `VT_ARRAY | VT_RECORD`, `VT_UI8`, `VT_LPWSTR`).
3. **`calcvba-com::automation::events` -> `calcvba-runtime::events::deliver` (`VT_BYREF` Escape Safety):**
   `automation/events.rs:195-205` passes `cell.clone_reference()` (raw `VT_BYREF` pointers into the COM server's stack `DISPPARAMS.rgvarg`) to `calcvba_runtime::events::deliver(key, dispid, &args)` and assumes `deliver` and the VBA event handler **never persist** a `VT_BYREF` `Variant` past `deliver`'s return (otherwise the stored `VT_BYREF` pointer dangles after `sink_invoke` returns).
4. **`calcvba-com::typed_slots::native_values` -> `calcvba-com::typed_slots::plan` & `calcvba-host-api::with_native_callback_sync`:**
   - `native_values.rs:471-474, 551, 610, 779` assumes `plan::visible_signature` / `plan::is_dispatch` guarantees `member.parameter_types.len() <= plan::MAX_NATIVE_PARAMETERS`, `member.vtable_slot.is_some()` whenever `!dispatch`, and `canonical[index]` always appears in `indices` before `index`.
   - `long_sync.rs:22-61` assumes `calcvba_host_api::with_native_callback_sync` invokes `publish` and `refresh` strictly synchronously on the owning thread with no concurrent mutable borrow of `MemberArguments`, and guarantees `refresh` runs even if the re-entrant VBA callback errors or unwinds.
5. **`calcvba-native-template::com_library` -> `calcvba-build::native_com` (Caller-Owned `[in]` Parameters):**
   `com_library.rs:658-666, 736-738` passes borrowed copies of `[in]` `VT_BSTR`, `VT_DISPATCH`, and `VT_VARIANT` cells via `libffi` and releases them in `borrowed` after the call. It assumes compiled VBA COM wrappers emitted by `calcvba-build/src/native_com.rs` follow COM `[in]` rules (cloning before mutating ByVal parameters and never freeing caller-owned `[in]` cells).
6. **`calcvba-com::windows_vtable` -> `calcvba-com::windows_runtime_state::bind_native_runtime_object_result_shared` (Error-Path Reference Ownership):**
   `windows_vtable.rs:1066-1079` and `:1411-1415` zero out `ByRefCell::Interface` / pass `OutCell::Interface` to `bind_dispatch_result` assuming `bind_native_runtime_object_result_shared` releases the transferred COM interface reference on **every** `Err` path (including poisoned `Mutex`!). Pass 3 should verify `bind_native_runtime_object_result_shared` does not leak `dispatch` when returning `Err`.
7. **`calcvba-com::windows_runtime_state` -> `calcvba-com::windows_connection_point` (Sink Teardown & Lock Ordering):**
   `WindowsComClientState::Drop` (`windows_runtime_state.rs:99-148`) calls `unadvise_connection_point` and `release_dispatch` / `release_unknown` while `WindowsComClientState` is being dropped (outside `Mutex`), assuming no COM `Unadvise`/`Release` re-entrantly locks an already-held `Mutex<WindowsComClientState>` (deadlock) on the same thread. Pass 3 should verify all callers that release bindings/subscriptions drop the `MutexGuard` before calling `unadvise_connection_point` or `release_dispatch`.
8. **`calcvba-pe` & `calcvba-aot` -> `calcvba-native-template` (`HELPER_ABI` & Unwind Table Contract):**
   `calcvba-aot/src/lib.rs:296-330` and `calcvba-pe/src/{lib,elf}.rs` assume every Cranelift code relocation is PC-relative (`X86PCRel4`/`X86CallPCRel4`/`X86CallPLTRel4`), every `HELPER_ABI`-matched template preserves the exact calling convention and argument types of `helpers-v1.txt` / `helpers-linux-x64-v1.txt`, and `calcvba-native-template/src/exe_main.rs:51-55` computes `ENTRIES + delta as i32 as isize` matching `elf.rs:834-835` within ±2 GiB.
