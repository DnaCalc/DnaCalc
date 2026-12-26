# Pass 3 Concurrency, Async & Cross-Boundary Audit — Seam 3C: CalcVBA Internal Concurrency, Coroutines, COM, JIT, HAL & Services

**Repository Audited (Read-Only):** `CalcVBA`
**Pass 2 Inputs Cross-Checked:** `p2-09-calcvba-automation-runtime.md`, `p2-10-calcvba-jit-abi-coroutines.md`, `p2-11-calcvba-com-aot.md`, `p2-12-calcvba-hal-engine-vm3.md`, `p2-13-calcvba-compiler-services.md`

**Pass 3 New / Cross-Boundary Finding Summary:**
- **CRITICAL:** 3
- **HIGH:** 6
- **MEDIUM:** 3
- **LOW:** 0
- **Total:** 12 verified cross-boundary findings

**Pass 2 Cross-Crate Assumption Verification Summary (36 total across P2-09 – P2-13):**
- **VERIFIED:** 13
- **PARTIALLY REFUTED:** 13
- **REFUTED:** 10

---

## Pass 3 Cross-Boundary & Concurrency Findings

### CRITICAL

#### 1. **[CRITICAL] Same-Thread Re-Entrant `Mutex<WindowsComClientState>` Deadlock Across 8 Live Foreign COM Call Sites** (`CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:175-182,475-530,645-693,923-929,948-980,1037-1057`, `CalcVBA/crates/calcvba-com/src/windows_invoke.rs:3406-3422,3571-3586`)

- **Failure Mechanism:**
  `WindowsComClientState` is wrapped in a non-reentrant `Arc<Mutex<WindowsComClientState>>` shared between the owning VBA STA thread and COM event sinks (`callback_sink`, `windows_runtime_state.rs:156-199`). While `subscribe_event_shared` carefully drops the lock before `Advise` (`:1020`: *"the state lock is deliberately dropped here because Advise can re-enter"*) and `unsubscribe_event_shared` drops it before `Unadvise` (`:1084-1094`), **eight other production paths invoke live foreign COM methods (`IConnectionPoint::Unadvise`, `IUnknown::Release`, `IUnknown::AddRef`, `IDispatch::GetIDsOfNames`, `IDispatch::GetTypeInfo`/`GetContainingTypeLib`) while actively holding `MutexGuard<WindowsComClientState>`:**
  1. `subscribe_event_shared` rollback (`windows_runtime_state.rs:1037-1057`): locks `com_state` (`:1037`), observes the binding vanished mid-subscribe, and calls `release_subscription_transport(...)` -> `unadvise_connection_point(native)` (`:1048`) **while still holding `state`**.
  2. `subscribe_event_shared` lazy typelib recovery (`windows_runtime_state.rs:948-980`): locks `com_state` (`:948`) and calls `build_metadata_blob_from_dispatch(dispatch, &prog_id)` (`:975`), which invokes COM `IDispatch::GetTypeInfo`, `ITypeInfo::GetContainingTypeLib`, and `Release` **while holding `state`**.
  3. `release_object_binding_shared` (`windows_runtime_state.rs:927-928`) -> `release_object_binding` (`:493, 515, 523`): invokes `release_dispatch(held)`, `release_dispatch(binding.native_dispatch)`, and `release_unknown(binding.native_unknown)` **while holding `state`**.
  4. `callback_sink` (`windows_runtime_state.rs:175-182`): locks `com_state` (`:175`), finds `!state.subscriptions.contains_key(&subscription)`, and calls `release_unbound_event_dispatches(args)` -> `release_dispatch(*dispatch)` (`:180, :206`) **while holding `state`**.
  5. `execute_bound_variant_with_shared_state` (`windows_invoke.rs:3406-3422`) and `execute_bound_runtime_call_result_with_shared_state` (`windows_invoke.rs:3571-3586`): acquire `com_state.lock()` and call `resolve_member_dispid_cached(&mut state, dispatch, ...)` -> `get_dispid_by_name(dispatch, &spec.name)` (`windows_runtime_state.rs:765`, live COM `IDispatch::GetIDsOfNames`) **while holding `state`**.
  6. `insert_bound_object_binding_shared` (`:829-830` -> `:654` `release_unknown`), `register_app_object_shared` (`:838-839` -> `:681` `release_dispatch`), and `app_object_shared` (`:847-848` -> `:690` `add_ref_dispatch`): all call foreign COM `AddRef`/`Release` **while holding `state`**.

  On a Windows STA thread, any out-of-process COM RPC (`Unadvise`, `Release`, `GetIDsOfNames`, `GetTypeInfo`) runs the COM modal message loop, allowing an incoming COM event from the server (e.g., Excel/Office) to dispatch synchronously into `callback_sink` (`:175`) on the same thread; similarly, an in-process COM server or CalcVBA `CompatObjectBase` object whose `Release`/`Unadvise` fires a final event or re-enters VBA locks `com_state` on the same thread -> **permanent same-thread `Mutex` deadlock**, hanging the host (DNA Calc or Excel).

- **Code Reference:**
  - `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:175-182, 201-209` (`callback_sink`, `release_unbound_event_dispatches`)
  - `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:475-530, 645-693, 740-768, 825-849, 923-929, 948-980, 1037-1057`
  - `CalcVBA/crates/calcvba-com/src/windows_invoke.rs:3406-3422, 3571-3586`

- **Minimal Fix:**
  Adopt a strict "extract under lock, invoke COM after `drop(state)`" discipline at every site:
  - `subscribe_event_shared`: drop `state` before `build_metadata_blob_from_dispatch` (retaining `AddRef`'d `dispatch` across the unlocked window) and drop `state` before calling `release_subscription_transport` in the `:1042-1052` rollback path.
  - `release_object_binding_shared`, `register_app_object_shared`, `insert_bound_object_binding_shared`, and `callback_sink`: extract the raw COM pointers (`Vec<*mut RawIDispatch>` / `*mut c_void`) into locals, drop the `MutexGuard`, and then call `release_dispatch` / `release_unknown`.
  - `resolve_member_dispid_cached` callers in `windows_invoke.rs`: read cache under lock, drop lock, call `get_dispid_by_name(dispatch, &spec.name)`, then re-lock only to insert into `binding.member_dispids`.

---

#### 2. **[CRITICAL] Cross-Crate Lifetime-Erasure Use-After-Free of `NestedHost(*mut Session<'static>)` Across `calcvba-debug-agent` ↔ `calcvba-vm3::run_in_frame` Unwind Boundary** (`CalcVBA/crates/calcvba-debug-agent/src/session.rs:423-436,2099-2103,2259-2263`, `CalcVBA/crates/calcvba-vm3/src/debug.rs:1856-1887`)

- **Failure Mechanism:**
  1. In `calcvba-debug-agent/src/session.rs`, both `Session::execute_immediate` (`:2100-2102`) and `Session::evaluate_idle` (`:2259-2263`) erase `&mut Session<'p>` to a raw pointer `*mut Session<'static>` wrapped in `NestedHost` (`:423`) and hand `Box::new(NestedHost(...))` across the crate boundary into `vm.debug_execute_nested` / `vm.debug_execute_idle`.
  2. `NestedHost`'s `SAFETY` invariant (`session.rs:427-428`) explicitly relies on `calcvba-vm3` dropping the `Box<dyn DebugHost<'h> + 'h>` before `debug_execute_nested` / `debug_execute_idle` returns: *"the VM drops the host before that."*
  3. However, `Vm3::run_in_frame` (`calcvba-vm3/src/debug.rs:1856-1887`) replaces `debugger.host` with `nested` (`:1861`), executes `self.run_frame_code(...)` (`:1873`), and restores `debugger.host = outer.host` ONLY on the normal return path at line `1878`, with **no RAII `Drop` guard**.
  4. If any panic unwinds out of `run_frame_code` (e.g., an internal VM panic, host HAL callback panic, or watch/compiler panic), `run_in_frame` unwinds without restoring `debugger.host`. `Box<NestedHost(*mut Session<'static>)>` remains installed inside `vm.debugger.host` after `execute_immediate`/`evaluate_idle` unwinds and `Session<'p>` drops (or moves out of scope). Any subsequent `Vm3` operation (or host `catch_unwind` recovery that resumes/detaches `Vm3`) invokes `NestedHost::attention` / `NestedHost::stopped` (`session.rs:429, 434`) and dereferences the freed `*mut Session<'static>` — **immediate cross-crate Use-After-Free**.
  5. *(Amplification with Pass 2 P2-12 Finding #2:)* The exact same unguarded path in `run_in_frame` simultaneously leaves `self.exec.programs[unit].program` pointing at the caller's freed `Box<CalcProgram>` and leaves `debugger.in_host` / `debugger.immediate` corrupted.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-debug-agent/src/session.rs:423-436` (`NestedHost`), `2093-2110` (`execute_immediate`), `2259-2263` (`evaluate_idle`)
  - `CalcVBA/crates/calcvba-vm3/src/debug.rs:1829-1895` (`Vm3::run_in_frame`)

- **Minimal Fix:**
  Install an RAII `Drop` guard in `Vm3::run_in_frame` (owning `&mut Vm3<'h>` plus `original`, `count`, `saved`, `breaks`, `watch_budget`) that unconditionally restores `debugger.host = outer.host` (dropping `NestedHost` before returning or unwinding), restores `exec.programs[unit].program`, truncates `cache`, and restores `debugger` state on every exit path. As defense in depth in `calcvba-debug-agent`, store `Rc<RefCell<Session<'p>>>` (already allocated in `hosted.rs:310`) or a `Weak` handle instead of raw `*mut Session<'static>` where possible.

---

#### 3. **[CRITICAL] Unwind-Safety Frame-Stack Corruption & Dangling `VT_BYREF` Escape Across `calcvba-com::automation::events` ↔ `calcvba-jit::events::JitEventExecutor::deliver_event`** (`CalcVBA/crates/calcvba-com/src/automation/events.rs:195-205`, `CalcVBA/crates/calcvba-jit/src/events.rs:48-112`)

- **Failure Mechanism:**
  1. `calcvba-com/src/automation/events.rs:195-204` (`sink_invoke`) constructs raw `VT_BYREF` `Variant`s (`cell.clone_reference()`) pointing directly into the foreign COM server's stack-allocated `DISPPARAMS.rgvarg`, and calls `calcvba_runtime::events::deliver(key, dispid, &args)` inside `std::panic::catch_unwind(...)` (`:202-204`). On panic, `sink_invoke` catches the unwind and returns `DISP_E_EXCEPTION` (`51`) to the COM server, which then returns and destroys its stack `DISPPARAMS.rgvarg`.
  2. When the active executor is the JIT (`calcvba-jit/src/events.rs:26-149`, `JitEventExecutor::deliver_event`), lines `74-94` place those `VT_BYREF` `Variant`s into a temporary `JitFrame.temps` and push `frame` onto `run.frames` (`:94`), invoke `invoke_project_member_with_me` (`:98`), and pop `frame` ONLY after normal return at line `110` — **with no RAII `Drop` guard**.
  3. If `invoke_project_member_with_me` panics, stack unwinding skips lines `109-112`, is caught by `automation/events.rs:202`, and returns control to the COM server (which destroys `DISPPARAMS.rgvarg`) and then back to the outer JIT run (`run`).
  4. The orphaned temporary `JitFrame` — still holding raw `VT_BYREF` pointers to the COM server's dead stack — **remains pushed on top of `run.frames`**. When the outer JIT frame resumes or unwinds/recycles, frame indexing, local/temp access, and `after_jit_frame_pop` operate on the wrong frame and can dereference dangling `VT_BYREF` pointers (**frame-stack corruption & UAF**).

- **Code Reference:**
  - `CalcVBA/crates/calcvba-com/src/automation/events.rs:195-218` (`sink_invoke`, `catch_unwind`)
  - `CalcVBA/crates/calcvba-jit/src/events.rs:48-112` (`JitEventExecutor::deliver_event` unguarded `push_frame`/`pop_frame`)

- **Minimal Fix:**
  Introduce a small `struct PopEventFrame(*mut JitRun);` RAII `Drop` guard created immediately after `unsafe { &mut *run }.push_frame(frame)` at `calcvba-jit/src/events.rs:94` whose `Drop` pops the temporary frame and runs `after_jit_frame_pop(run_ref)` unconditionally on both normal return and panic unwind.

---

### HIGH

#### 4. **[HIGH] Cross-Crate IR Verification Bypass on Public Execution & Compilation Entrypoints (`Engine::prepare_image_session`, `Vm3::link`, `JitEngine::compile_image`)** (`CalcVBA/crates/calcvba-engine/src/engine.rs:1279-1289`, `CalcVBA/crates/calcvba-vm3/src/lib.rs:701-745`, `CalcVBA/crates/calcvba-jit/src/runtime.rs:20-37`)

- **Failure Mechanism:**
  While `CalcImage::from_bytes` (`calcvba-ir/src/image.rs:155`), `calcvba-host/src/image.rs:44-47`, `calcvba-host/src/lib.rs:301`, and `calcvba-jit/src/native.rs:178` run `verify_program` (and `check_record_layout_refs`), three public cross-crate execution/compilation entrypoints bypass structural IR verification completely:
  1. `Engine::prepare_image_session(&self, image: CalcImage)` (`calcvba-engine/src/engine.rs:1279-1289`) calls only `image.validate()` (`calcvba-ir/src/image.rs:175-202`, which checks only format string, version, non-empty, and `entry < programs.len()`) and **never calls `image.verify()`**. Because `CalcImage` implements `serde::Deserialize` with `pub programs: Vec<CalcProgram>`, any caller deserializing or constructing `CalcImage` directly bypasses `verify_program`.
  2. `Vm3::link` / `Vm3::link_with_budget` (`calcvba-vm3/src/lib.rs:701-745`) calls only `validate_links()`, never `verify_program`.
  3. `JitEngine::compile_image` / `compile_image_with_configuration` (`calcvba-jit/src/runtime.rs:20-37`, `lowering.rs:188-225`) never calls `verify_program`.

  Downstream evaluators explicitly rely on `verify_program` as a safety/non-panicking precondition — e.g., `calcvba-eval/src/real.rs:235-297` performs unchecked `stack[held]`, `held -= 1`, and `operands.next().expect(...)` assuming `real_steps_balance` passed, and `calcvba-jit/src/lowering/defer.rs:357, 374-386, 544-546` skips upfront lowering checks assuming `verify_program` validated `LoadProcRef`, `Real`, and `RecordGet`. Unverified IR triggers panics or deferred runtime `JitError::Unsupported` faults.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-engine/src/engine.rs:1279-1290` (`prepare_image_session` calling `image.validate()`)
  - `CalcVBA/crates/calcvba-ir/src/image.rs:160-202` (`verify()` vs `validate()`)
  - `CalcVBA/crates/calcvba-vm3/src/lib.rs:701-776` (`Vm3::link_with_budget`)
  - `CalcVBA/crates/calcvba-jit/src/runtime.rs:20-37` (`JitEngine::compile_image*`)

- **Minimal Fix:**
  Call `image.verify()` instead of `image.validate()` in `Engine::prepare_image_session` (`engine.rs:1283`), and verify every `CalcProgram` in `Vm3::link_with_budget` and `JitEngine::compile_image_with_configuration` (or wrap verified programs in a `VerifiedProgram` newtype produced by `verify_program`).

---

#### 5. **[HIGH] Stacked/Tree Borrows Provenance Invalidation Across `Box` Move Boundaries (`ScopedCallbacks` in `native_callback.rs` & `Box` Cells in `declare.rs`) and Third `Variant::as_variant_cell_ptr(&self)` Mutation Site** (`CalcVBA/crates/calcvba-rt-abi/src/native_callback.rs:43-79`, `CalcVBA/crates/calcvba-jit/src/callbacks.rs:41-108`, `CalcVBA/crates/calcvba-vm3/src/lib.rs:9547-9561`, `CalcVBA/crates/calcvba-hal/src/adapters/standard/declare.rs:740-785`, `CalcVBA/crates/calcvba-com/src/typed_slots/native_values.rs:80-82`)

- **Failure Mechanism:**
  Auditing cross-crate raw-pointer provenance assumptions exposed three distinct Stacked/Tree Borrows aliasing violations:
  1. **`ScopedCallbacks<T>` (`native_callback.rs:43-79`):** `ScopedCallbacks::register` derives `executor = NonNull::new_unchecked(&raw mut *self.executor)` (`:69`) from `self.executor: Box<T>` and registers that raw pointer in TLS `CALLBACK_SLOTS` (`:73`). Both `calcvba-jit/src/callbacks.rs:47, 107` (`register_callbacks`) and `calcvba-vm3/src/lib.rs:9548, 9577` (`prepare_native_callback_args`) then **return `ScopedCallbacks<T>` by value**. Moving `Box<T>` by value retags `Box`'s `Unique`/`noalias` pointer, invalidating the `NonNull<T>` already stored in `CALLBACK_SLOTS`. When the native DLL invokes the `AddressOf` thunk, `invoke_slot` dereferences the invalidated raw pointer -> Stacked/Tree Borrows UB.
  2. **`declare.rs` `After` vector moving `Box<VARIANT>` / `Box<Variant>` after exposing raw pointers (`declare.rs:740-785`):** `AutomationRecordArray` stores `cell: Box<VARIANT>` (`pointer_helpers.rs:553`). `declare.rs:745` captures `word = array.as_cell_ptr().expose_provenance()` and then moves `array` by value into `after.push(After::RecordArray { array, ... })` (`:746`) — and performs the identical move on `Box<Variant>` for `After::AnsiArray` (`:753-758`) and `After::Temp` (`:774-782`). Both the move into `After` and any subsequent `Vec<After>` reallocation move the `Box` by value, retagging its `Unique`/`noalias` provenance and invalidating the raw pointer passed to the native C DLL. (The heap address itself does not change, so this is not a stack-dangling UAF, but is strict Stacked/Tree Borrows UB under Miri/LLVM `noalias`.)
  3. **Third `Variant::as_variant_cell_ptr(&self)` mutation site (`calcvba-com/src/typed_slots/native_values.rs:80-82`):** Extending Pass 2 P2-09 Finding #6 (`hal/com.rs:308` and `com/automation/early.rs:530`), `NativeVariant::as_mut_ptr(&mut self) -> *mut VARIANT` calls `self.0.as_variant_cell_ptr().cast()` — passing `&self.0` (`SharedReadOnly`) to derive a `*mut VARIANT` that COM `IDispatch::Invoke` and dual vtable calls mutate in place.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-rt-abi/src/native_callback.rs:43-79` (`ScopedCallbacks`)
  - `CalcVBA/crates/calcvba-jit/src/callbacks.rs:41-108` (`register_callbacks`), `CalcVBA/crates/calcvba-vm3/src/lib.rs:9547-9580` (`prepare_native_callback_args`)
  - `CalcVBA/crates/calcvba-hal/src/adapters/standard/declare.rs:740-785`, `CalcVBA/crates/calcvba-runtime/src/pointer_helpers.rs:552-555, 619-621`
  - `CalcVBA/crates/calcvba-com/src/typed_slots/native_values.rs:79-82` (`NativeVariant::as_mut_ptr`)

- **Minimal Fix:**
  - In `ScopedCallbacks<T>`, store `executor: NonNull<T>` (created via `Box::into_raw`, freed via `Box::from_raw` in `Drop` *after* dropping `registrations`) so moving `ScopedCallbacks` never retags a `Box<T>`.
  - In `AutomationRecordArray` and `declare.rs`'s `After::AnsiArray`/`After::Temp`, hold raw `NonNull<VARIANT>` / `NonNull<Variant>` (via `Box::into_raw` + `Drop`), or pre-allocate `after` and extract pointers only after all `After` entries are placed in their final pinned storage.
  - Replace `self.0.as_variant_cell_ptr().cast()` in `native_values.rs:81` with a `&mut self` `Variant::as_variant_cell_mut_ptr(&mut self) -> *mut c_void` method.

---

#### 6. **[HIGH] Poisoned-Mutex COM `IDispatch*` Leaks in `bind_native_dispatch_result_shared` / `register_app_object_shared` and Un-Cleared Rejected `VARIANT` Result Leak in `declare.rs`** (`CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:833-841,889-921`, `CalcVBA/crates/calcvba-com/src/windows_bridge.rs:470-488,503,528`, `CalcVBA/crates/calcvba-hal/src/adapters/standard/declare.rs:1153-1165`)

- **Failure Mechanism:**
  Two cross-crate ownership-transfer error paths leak caller-owned COM/Automation resources:
  1. **`bind_native_dispatch_result_shared` (`windows_runtime_state.rs:889-900`, called by `bind_native_runtime_object_result_shared:913`) and `register_app_object_shared` (`:833-841`, called by `windows_bridge.rs:481, 503, 528`):** Callers transfer ownership of a retained `dispatch: *mut RawIDispatch` (`windows_vtable.rs:1066-1079, 1411-1415` zero out their local slots; `windows_bridge.rs:471` explicitly documents *"which this method takes over (and releases when it fails)"*). However, both functions call `let mut state = lock_state(com_state, ...)?;` *before* wrapping `dispatch` in an RAII `ObjectRef` or release guard. If `com_state` is poisoned, `?` returns `Err(...)` without calling `release_dispatch(dispatch)`, permanently leaking the COM interface reference. (Notably, `bind_native_dispatch_result` at `:462` does not even use `state`, making the lock in `bind_native_dispatch_result_shared` completely unnecessary.)
  2. **`declare.rs` rejected `ResultShape::Variant` (`declare.rs:1153-1165`):** When a native `Declare` returns a `VARIANT` (`result: [u64; 3]`), line `1155` calls `Variant::adopt_automation_cell(result.as_ptr().cast())`. If the callee returns any `VARTYPE` rejected by `adopt_automation_cell` (e.g., `VT_LPWSTR`, `VT_RECORD`, `VT_ARRAY | VT_RECORD`, `VT_UI8`, `VT_BYREF`), lines `1157-1163` return `Err(vba_fault(...))` **without calling `calcvba_automation::oleaut::variant_clear(result.as_mut_ptr().cast())`** — permanently leaking any owned `BSTR`, `SAFEARRAY`, `IUnknown`, or `IDispatch` held in `result` (unlike `calcvba-com/src/typed_slots/native_values.rs:114-119`, which clears rejected cells properly).

- **Code Reference:**
  - `CalcVBA/crates/calcvba-com/src/windows_runtime_state.rs:833-841, 889-921`
  - `CalcVBA/crates/calcvba-com/src/windows_bridge.rs:470-488, 503, 528`
  - `CalcVBA/crates/calcvba-hal/src/adapters/standard/declare.rs:1153-1165`

- **Minimal Fix:**
  - In `bind_native_dispatch_result_shared` and `register_app_object_shared`, release `dispatch` on `lock_state` error (or wrap `dispatch` in a local RAII `ReleaseOnDrop` guard before locking, disarmed once stored/transferred).
  - In `declare.rs:1157-1163`, call `unsafe { calcvba_automation::oleaut::variant_clear(result.as_mut_ptr().cast()) };` before returning `Err(vba_fault(...))`.

---

#### 7. **[HIGH] Cross-Crate `PolicyHost::enter_policy()` Coverage Gaps (`TypedInterpreter`, `JitImageSession` Field Path, `release_class_instance`) & Unchecked `OwnedSession::reload` While Parked** (`CalcVBA/crates/calcvba-vm3/src/typed.rs:78-200`, `CalcVBA/crates/calcvba-engine/src/engine.rs:488-535`, `CalcVBA/crates/calcvba-engine/src/default_instances.rs:87-109`, `CalcVBA/crates/calcvba-host/src/cache.rs:231-279`)

- **Failure Mechanism:**
  1. **`PolicyHost::enter_policy()` gaps:** `calcvba-hal::capability::authorize_host_operation` (`capability.rs:606-621`) iterates `ACTIVE_POLICIES` and returns `Ok(())` (fails open) when `ACTIVE_POLICIES` is empty. Auditing every execution and callback entry point across the workspace shows that while `Vm3::run_loop_body`, `JitEngine::execute_session_mode`, and `calcvba-host`'s `Session` entrypoints (`enter_activation`, `call_event_on_run`, `debug_idle`, `reset`) properly enter `enter_policy()`, three cross-crate entrypoints omit it:
     - `calcvba-vm3::typed::TypedInterpreter::{invoke, invoke_slots, resume}` (`typed.rs:78-200`) is a public API taking only `&mut TypedContext` with no policy guard; any direct caller outside `calcvba-host` executes `HostObject` COM/builtin callbacks with empty `ACTIVE_POLICIES`.
     - `JitImageSession::invoke_descriptor` `RuntimeMemberBacking::Field` branch (`engine.rs:488-535`) and `class_dispatch.rs:1000` (`invoke_field_directly`) read/coerce/overwrite object fields (dropping previous `Variant`s, which can trigger COM `Release`) without entering `host_services.enter_policy()`.
     - `ProjectRuntimeSession::release_class_instance` (`default_instances.rs:87-97`) drops `object` outside `host_services.enter_policy()`, so any foreign COM `Release` invoked during drop runs without active policy enforcement.
  2. **`OwnedSession::reload` while parked (`calcvba-host/src/cache.rs:231-279`):** Unlike `Session::reset` (`calcvba-host/src/lib.rs:830`), `OwnedSession::reload(&mut self, module)` never checks `self.waiting.get()` or `self.suspended.get()`. Because a parked run (`call_bound_waiting` returning `CallProgress::Waiting`) has already returned `&self`, a caller can legally call `owned_session.reload(new_module)` while parked. Line `277` swaps out the old `OwnedSession` and drops it without `cancel_waiting`: on native, `Session.parked` unwinds without entering `codepage`/`object_owner` (compounding P2-10 Finding #4); on WASM outside `coroutine::enter`, `Parked::drop` skips unwinding (`!waiting::available()`) and permanently leaks the ~3.3 MiB JSPI fiber and lifetime-erased closures.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-vm3/src/typed.rs:78-200`
  - `CalcVBA/crates/calcvba-engine/src/engine.rs:488-535`, `606-717`
  - `CalcVBA/crates/calcvba-engine/src/default_instances.rs:87-109`
  - `CalcVBA/crates/calcvba-host/src/cache.rs:231-279` (`OwnedSession::reload`)

- **Minimal Fix:**
  - Enter `let _policy = self.host_services.enter_policy();` in `ProjectRuntimeSession::{create_class_instance, invoke_member_values, invoke_member_values_with_writebacks, invoke_member_descriptor_with_writebacks, release_class_instance, drain_object_terminations}`. Document and enforce `PolicyHost::enter_policy()` (or require a policy token) on `TypedInterpreter` direct entrypoints.
  - In `OwnedSession::reload`, reject reloading while `s.waiting.get() || s.suspended.get() != 0` with `Err(Error::Reentry)` (or call `s.cancel_waiting()` before swapping on native and reject on WASM when `!calcvba_jit::waiting::available()`).

---

#### 8. **[HIGH] Early-Bound Dual Vtable `slot_thunks` Type Confusion on UDTs Containing Nested `DynamicArray(Record)` Fields** (`CalcVBA/crates/calcvba-runtime/src/class_dispatch/slot_thunks.rs:253-259,318-331`, `CalcVBA/crates/calcvba-automation/src/vba_record.rs:281,568-575,1643-1706`)

- **Failure Mechanism:**
  In `slot_thunks.rs`, top-level `VT_ARRAY` UDT parameters (`:263-269, :333-341`) carefully translate between Automation `FADF_RECORD` `SAFEARRAY`s (which store an `IRecordInfo*` at negative offset `-pointer_size`) and internal runtime UDT `SAFEARRAY`s (which carry `Arc<VbaRecordLayout>` without `FADF_RECORD`). However, for `VT_RECORD` parameters (`:253-259` `read_slot`, `:318-331` `write_slot`), `slot_thunks` calls `VbaRecord::clone_from_raw(target, Arc::clone(layout))` on inbound COM UDT memory and `VbaRecord::drop_raw` + `new.move_into_raw(target)` on outbound COM UDT memory **without projecting or rejecting nested `VbaRecordFieldKind::DynamicArray { element: Record(_) }` fields**.
  - On inbound calls from a COM client passing `Type Outer: items() As Inner: End Type`, `VbaRecord::clone_from_raw` treats the COM-provided `FADF_RECORD` `SAFEARRAY*` inside `Outer` as an internal runtime UDT array (`SafeArray::try_clone_from_raw_safearray`), mismatching its layout/metadata.
  - On outbound ByRef/`[out, retval]` writes, `move_into_raw` writes an internal runtime UDT `SAFEARRAY*` (missing `FADF_RECORD` and `IRecordInfo*`) directly into the COM caller's UDT struct, causing `oleaut32!SafeArrayCopy`/`SafeArrayDestroy` corruption or crashes in the COM client.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-runtime/src/class_dispatch/slot_thunks.rs:253-259` (`read_slot`), `318-331` (`write_slot`)
  - `CalcVBA/crates/calcvba-automation/src/vba_record.rs:281, 568-575, 1643-1706` (`DynamicArray` field clone/drop)

- **Minimal Fix:**
  Add a recursive `VbaRecordLayout::contains_record_array()` check: in `slot_thunks::{read_slot, write_slot}` for `VT_RECORD`, either translate nested `DynamicArray { element: Record(_) }` fields using `automation_safearray_to_vba_record_array` / `write_vba_record_array_to_automation_slot` (matching top-level UDT arrays) or reject UDT layouts containing nested `DynamicArray(Record)` with `DISP_E_TYPEMISMATCH` until projection is implemented.

---

#### 9. **[HIGH] `calcvba-comhost` Re-Entrant `CoCreateInstance` Refusal & Deferred `Class_Terminate`, Plus `SessionDebugger::drop` Swallowing Failed `detach_debugger` During Stop Pump** (`CalcVBA/crates/calcvba-comhost/src/lib.rs:343-377,426-464`, `CalcVBA/crates/calcvba-debug-agent/src/hosted.rs:427-433,545-550`, `CalcVBA/crates/calcvba-host/src/debug.rs:313-330`)

- **Failure Mechanism:**
  Two cross-boundary re-entrancy / lifecycle bugs:
  1. **`calcvba-comhost` re-entrant `CreateInstance` & between-run `Class_Terminate` (`comhost/src/lib.rs:365-376, 426-464`):** `with_session` (`:430`) swaps TLS `SESSION` to `SessionSlot::Running` across the entire VBA invocation. While re-entrant `IDispatch::Invoke` on an existing object succeeds via the active VM3/JIT `ExecutorScope`, any re-entrant `IClassFactory::CreateInstance` (`factory_create_instance:366`) on the same STA thread (e.g., VBA calls Excel/COM which instantiates another class from the same COM DLL) enters `with_session`, sees `SessionSlot::Running`, and unconditionally fails with `E_FAIL` (`"COM re-entry requires a suspended VBA session"`). Additionally, `comhost` never installs a `parked_termination_hook` or drains `OwnerTerminationChannel` when a COM client releases the final reference to a project object *between* VBA runs; `Class_Terminate` stays parked indefinitely if no subsequent COM call enters `with_session`.
  2. **`SessionDebugger::drop` / `LaunchedDebugger::drop` during `Options::pump` (`hosted.rs:427-433, 545-550`):** While VBA is paused at a breakpoint, `hosted.rs` invokes `Options::pump` (the host UI message loop) while `Session.executing` is mutably borrowed. If the host tears down the workbook/debugger (dropping `SessionDebugger`) from inside `pump`, `self.session.detach_debugger()` (`calcvba-host/src/debug.rs:317-320`) returns `Err(Error::Reentry)` because `executing` is mutably borrowed. `SessionDebugger::drop` (`:431`) and `LaunchedDebugger::drop` (`:548`) silently discard this error (`let _ = self.session.detach_debugger();`). `AttachPoint` and `ThreadOutputTapGuard` are destroyed, yet `AgentHost`, breakpoints, and `DebugHooks` remain permanently attached to `OwnedSession` after the debugger was dropped.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-comhost/src/lib.rs:365-376` (`factory_create_instance`), `426-464` (`with_session`)
  - `CalcVBA/crates/calcvba-debug-agent/src/hosted.rs:427-433` (`SessionDebugger::drop`), `545-550` (`LaunchedDebugger::drop`)
  - `CalcVBA/crates/calcvba-host/src/debug.rs:313-330` (`Session::detach_debugger`)

- **Minimal Fix:**
  - In `calcvba-comhost`, allow re-entrant class instantiation through the active `events::EventExecutor` (or a re-entrant creator hook on `ExecutorScope`) when `SESSION` is `Running`, and register a `parked_termination_hook` / drain pending terminations when between-run `Release` parks the last reference.
  - In `calcvba-debug-agent/src/hosted.rs`, record a shared `detached: Rc<Cell<bool>>` flag set in `SessionDebugger::drop` / `LaunchedDebugger::drop` so `AgentHost::stopped` / `attention` immediately exits the stop loop (returning `Resume::Continue` / `Terminate`) and triggers `detach_debugger` as soon as the active execution frame unwinds.

---

### MEDIUM

#### 10. **[MEDIUM] `calcvba-service` Detached `accept` Thread Leak & Missing Parent-Directory Check on Explicit `CALCVBA_SERVICE_ENDPOINT` / `--listen` Paths** (`CalcVBA/crates/calcvba-service/src/listen.rs:111-184,303-325`, `CalcVBA/tools/calcvba-skills/src/service.rs:83-87,512-533`)

- **Failure Mechanism:**
  1. While `tools/calcvba-skills/src/service.rs:512-533` (`platform::private_dir`) enforces a `0o700` owner-owned directory (`$XDG_RUNTIME_DIR/calcvba` or `<temp>/calcvba-<uid>`) for **default** launches, setting `CALCVBA_SERVICE_ENDPOINT` (`service.rs:84-87`) or invoking `calcvba-service --listen <path>` directly bypasses `private_dir()`. Because `calcvba-service/src/listen.rs:303-325` performs neither a parent-directory `0o700`/UID check nor `SO_PEERCRED`/`getpeereid` peer verification, any explicit Unix socket path in `/tmp` or a shared directory directly exposes P2-13 Finding #2's `bind`+`chmod 0o600` TOCTOU to local privilege escalation.
  2. In `listen_until_idle` (`listen.rs:121`), `thread::spawn(move || accept(listener, tx))` is detached with no shutdown wakeup. When `listen_until_idle` returns on `shutdown` (`:176`) or `idle` (`:137, :155`), unlinking the socket path (`bound = None`) does **not** unblock `UnixListener::accept` in the background thread, leaking the OS thread and listening socket FD for the lifetime of any embedding process.

- **Code Reference:**
  - `CalcVBA/crates/calcvba-service/src/listen.rs:111-184` (`listen_until_idle`), `303-325` (Unix `bind`/`accept`/`client`)
  - `CalcVBA/tools/calcvba-skills/src/service.rs:83-87, 512-533` (`ServiceConfig::from_env_for`, `platform::private_dir`)

- **Minimal Fix:**
  Validate parent directory ownership (`uid == geteuid()`, `!is_symlink`, `mode & 0o077 == 0`) and `SO_PEERCRED`/`getpeereid` directly inside `calcvba-service/src/listen.rs` (regardless of how the endpoint path was supplied), and signal/wake the `accept` thread on shutdown (e.g., via non-blocking `accept` + `poll`/self-pipe or connecting once on shutdown before joining).

---

#### 11. **[MEDIUM] `calcvba-lib` `Like` Operator Performs Unbounded `O(|s| * |p|)` Work and Per-Character Allocations Bypassing `MAX_VBA_STEPS`** (`CalcVBA/crates/calcvba-lib/src/pure.rs:1076-1251`)

- **Failure Mechanism:**
  Although `calcvba-lib/src/pure.rs:1216-1251` (`like_match`) properly uses NFA state-set simulation (avoiding exponential backtracking), it executes inside a single VM/JIT intrinsic call with **no work ceiling and no `MAX_VBA_STEPS` accounting**, and allocates a fresh `vec![false; p.len() + 1]` on every UTF-16 code unit of `s` (`:1228`). Evaluating `String(500_000, "a") Like String(500_000, "*")` executes ~2.5 × 10^11 iterations and ~250 GB of transient allocations inside 1 VBA step, hanging or OOMing the owning VBA thread despite a finite `max_steps` execution budget. (By contrast, `DoEvents` at `calcvba-lib/src/host.rs:554-558` delegates directly to `host.events().do_events_variant()` and respects host policy.)

- **Code Reference:**
  - `CalcVBA/crates/calcvba-lib/src/pure.rs:1076-1251` (`like`, `like_tokens`, `like_match`)

- **Minimal Fix:**
  Reuse two pre-allocated `Vec<bool>` buffers (`current`, `next`) with `std::mem::swap` + `.fill(false)` instead of allocating per code unit, collapse consecutive `LikeToken::Any` (`*`) tokens in `like_tokens` (turning `*****` into a single `*`), and enforce a bounded work budget (returning `LibError::new(7, "Out of memory")` or a typed budget fault if `s.len() * p.len()` exceeds the cap).

---

#### 12. **[MEDIUM] `calcvba-excel` `WakeWindow` Stale-`HWND` Recycling Race & Permanent Wakeup Silencing on `PostMessageW` Failure** (`CalcVBA/tools/calcvba-excel/src/xll.rs:881-977`)

- **Failure Mechanism:**
  1. `WakeWindow::waker()` (`xll.rs:937-946`) captures raw `window: isize` (`HWND`) inside an `Arc<dyn Fn() + Send + Sync>` invoked from `calcvba-debug-agent`'s background transport threads. Although `xlAutoClose` (`:321-324`) calls `host.stop_debugging()` before dropping `WakeWindow` (`DestroyWindow`), `AttachPoint`'s listener/reader threads are detached rather than synchronously joined, so a racing transport thread can call `PostMessageW(window as HWND, WM_CALCVBA_WAKE, 0, 0)` *after* `DestroyWindow` — potentially posting `WM_APP + 0x0C5A` to an unrelated Excel window if Windows recycles the `HWND` value.
  2. In `waker()` (`:941-945`), `if !posted.swap(true, Ordering::AcqRel)` sets `posted = true` before calling `PostMessageW(...)` and **ignores the return value**. If `PostMessageW` fails (`0`, e.g., thread message queue temporarily full), `wake_procedure` never runs to clear `posted`, permanently suppressing all future debugger wake-ups for the rest of the Excel session.

- **Code Reference:**
  - `CalcVBA/tools/calcvba-excel/src/xll.rs:312-326` (`xlAutoClose`), `881-977` (`WakeWindow`, `wake_procedure`)

- **Minimal Fix:**
  Store `window` in an `Arc<AtomicIsize>` cleared to `0` (`swap(0, AcqRel)`) in `WakeWindow::drop` *before* calling `DestroyWindow` (and bail out in `waker` if `0`), and if `PostMessageW(...) == 0`, reset `posted.store(false, Ordering::Release)` so subsequent wakeups are not permanently silenced.

---

## Pass 2 Cross-Crate Assumption Verification Table

Every cross-crate assumption recorded across Pass 2 slices `p2-09` through `p2-13` (36 total) was verified directly against production code in `CalcVBA`:

| # | Pass 2 Source | Cross-Crate Assumption | Verdict | Direct Verification Evidence & Notes |
|---|---|---|---|---|
| 1 | P2-09 #1 | `SafeArray` cross-thread ownership (`safe_array.rs:278-293`): no crate sends/drops object-bearing `SafeArray` off-thread | **REFUTED** | `ComEventCallbackValue` (`calcvba-com/src/runtime_state.rs:315-355`) and `SafeArray: Send/Sync` allow `ObjectRef`/`HostObject` (`Rc`) to cross threads and drop off-thread after owner expiry (P2-09 #1, P2-11 #2). `calcvba-service` (`listen.rs:123-184`, `run.rs`) and `calcvba-debug-agent` (`hosted.rs`) keep all `Session`/`Variant` state strictly on the owning thread. |
| 2 | P2-09 #2 | Direct JIT access to `VbaRecord::START_OFFSET`, `ProjectObjectLayout` (`ProjectFieldStore.cells`), and `RuntimeObjectOwner::pending_flag` | **VERIFIED** | `take_own_fields` (`calcvba-jit/src/inline.rs:2784-2839`) runs only in frameless numeric/Boolean bodies (`frameless.rs:1-21`) that never invoke runtime helpers mutating `ProjectFieldStore` or overlapping `fields.borrow_mut()`. `pending_flag()` (`calcvba-jit/src/runtime.rs:535`) points into `JitSession`'s `Arc<OwnerTerminationChannel>`, outliving every frame. *(Note: `VbaRecord` itself still has single-crate `as_slice()` aliasing UB per P2-09 #6.)* |
| 3 | P2-09 #3 | `Variant::as_variant_cell_ptr`, `by_ref`, `from_trusted_cell`, `from_trusted_wire_bytes` aliasing & validity | **REFUTED** | Found a **3rd** production `SharedReadOnly` mutation site at `calcvba-com/src/typed_slots/native_values.rs:80-82` (`NativeVariant::as_mut_ptr` calling `as_variant_cell_ptr(&self)`) in addition to `hal/com.rs:308` and `com/automation/early.rs:530` (**Pass 3 Finding 5**). All remaining `by_ref` sites (`slot_thunks.rs`, `plain.rs`, `helpers.rs:4785`, `vm3/src/lib.rs:9236`) use `&mut`/raw pointers to live cells. |
| 4 | P2-09 #4 | TLS save/restore across parked `corosensei` coroutines (`CURRENT_OWNER`, `THREAD_ERROR_INFO`, `BUILT_ON_THREAD`, `CALLBACK_SLOTS`, etc.) | **PARTIALLY REFUTED** | `calcvba-host::run_waiting` (`lib.rs:1759-1761`) enters `codepage` and `object_owner` outside the coroutine, and `waiting::park` (`waiting.rs:169-185`) detaches `PolicyDepth`, `EXECUTORS`, and `wait`. However, `Session::drop` (`lib.rs:609-639`) and `OwnedSession::reload` (`cache.rs:231-279`) drop parked coroutines without entering `object_owner`/`codepage`, and `BUILT_ON_THREAD`, `THREAD_ERROR_INFO`, `ROUTE`/`SERVER`, `OUTPUT_TAPS`, and `ACTIVE_FRAME` are unisolated across parked runs (P2-10 #4, **Pass 3 Finding 7**). `CALLBACK_SLOTS` cannot span a park because `rt_jit_declare_call_to_slot` sets `wait::scope(false)` (`helpers.rs:4942`). |
| 5 | P2-09 #5 | Process-global `CLASS_DUAL_VTBLS`, `IMPL_VTBLS`, `COMPILED_SLOTS`, `CLASS_TYPE_INFOS` pointer lifetime | **VERIFIED** | `build_runtime_class_descriptor` interns `&'static RuntimeClassDescriptor` for process lifetime (`class_descriptor.rs`), and `set_class_compiled_slots` / `set_interface_compiled_slots` (`class_dispatch.rs:100-148`) are used only by AOT `calcvba-native-template` images whose code stays loaded for the DLL/EXE lifetime (provided `DllCanUnloadNow` refcounts are fixed per P2-11 #13). |
| 6 | P2-09 #6 | `CompatObjectBase` `instance_id` uniqueness across bundles sharing a `RuntimeObjectOwner` | **PARTIALLY REFUTED** | Within one `ExecState`, `next_instance_id` is monotonic across bundles (`vm3/src/lib.rs:7408`, `rt-abi/src/lib.rs:898`) and `Collection`s start at `i32::MIN + 1` (`jit/src/runtime.rs:197`). However, if `RuntimeObjectOwner::fresh()` is exhausted and `Engine::prepare_image_session` (`engine.rs:1303`) falls back to `RuntimeObjectOwner::current()`, two sessions sharing the same owner both allocate from `INSTANCE_ID_BASE`, colliding in `q.parked` (P2-09 #19). |
| 7 | P2-09 #7 | Foreign `SAFEARRAY` `FADF_STATIC` clearing & `adopt_automation_cell` error-path `variant_clear` | **REFUTED** | `calcvba-com/src/typed_slots/native_values.rs:114-119` properly calls `VariantClear` on `adopt_automation_cell` `Err(vt)`, **but** `calcvba-hal/src/adapters/standard/declare.rs:1155-1164` fails to call `variant_clear` on `Err(vt)`, leaking returned COM payloads (**Pass 3 Finding 6**). |
| 8 | P2-09 #8 | Early-bound `slot_thunks` UDT layout compatibility (`VT_RECORD` with nested `DynamicArray(Record)`) | **REFUTED** | `slot_thunks.rs:253-259, 318-331` calls `VbaRecord::clone_from_raw` / `drop_raw` / `move_into_raw` directly on COM UDT memory without projecting or rejecting nested `DynamicArray { element: Record(_) }` fields (**Pass 3 Finding 8**). |
| 9 | P2-10 #1 | `waiting::start` / `invoke_waiting` / `invoke_member_waiting` lifetime contract across all callers | **PARTIALLY REFUTED** | All callers live in `calcvba-host` (`Session` at `lib.rs:1677`, `automatic_session.rs:606`, `OwnedSession` via `self_cell!` at `cache.rs:64-66`), where `Session.parked` is the first field and drops before `executable`/`module`/`host`. However, `OwnedSession::reload` (`cache.rs:231-279`) drops a parked session without checking `waiting` or entering `object_owner`/`codepage` (**Pass 3 Finding 7**), and WASM drops outside `coroutine::enter` leak `Parked` past `'a` (P2-10 #2). |
| 10 | P2-10 #2 | Owning-thread affinity of `CompiledImage`, `JitSession`, `NativeCode`, `WasmModule`, `Activation` | **VERIFIED** | Checked `calcvba-engine` (`engine.rs:1305-1335`), `calcvba-comhost` (TLS `SESSION` + `RPC_E_WRONG_THREAD`), `calcvba-native-template` (`owner::is_owner()`), `calcvba-service` (single main thread), and `calcvba-jit/src/code/{ahead,large}.rs` (worker threads only read immutable IR/ISA/Literals, touching zero runtime TLS/objects). |
| 11 | P2-10 #3 | `Activation` canonical global store pointer stability & `Alias` parent stability (`typed_stack.rs`) | **VERIFIED** | `TypedStack` wraps every `Frame.activation` in `Box<Activation<'static>>` (`typed_stack.rs:19`) and pops in strict LIFO order (`:1588-1590`). `stores` points to `ExecState.programs[unit].globals` (`automatic_session.rs:326-342`), which is fixed-length after link; `Session::reset` (`lib.rs:832-835`) and `debug_replace_program` require `executing.try_borrow_mut()`, which fails while `TypedStack` holds `executing.try_borrow()` (`lib.rs:1084`). |
| 12 | P2-10 #4 | `calcvba-jit/src/callbacks.rs` `AddressOf` thunk lifetime & `synchronous_native_callbacks` contract | **REFUTED** | `calcvba-rt-abi/src/native_callback.rs:15-39` properly gates `AddressOf` to allow-listed Linux `synchronous_native_callbacks` and Windows `user32!CallWindowProc*`, and `helpers.rs:4942` disables parking (`wait::scope(false)`). However, `ScopedCallbacks::register` (`native_callback.rs:69`) exposes `&raw mut *self.executor` from `Box<T>` and then `register_callbacks` (`callbacks.rs:107`) / `prepare_native_callback_args` (`vm3/src/lib.rs:9548`) moves `ScopedCallbacks<T>` by value, invalidating the registered raw pointer under Stacked/Tree Borrows (**Pass 3 Finding 5**). |
| 13 | P2-10 #5 | `decode_native_class_metadata` caller contract (`native-template`, `pe`, `build`) & `HELPER_ABI` | **VERIFIED** | The sole caller (`calcvba-native-template/src/classes.rs:114`) receives compiler-emitted bytes from `encode_native_class_metadata` validated by `HELPER_ABI` (`calcvba-pe/src/lib.rs:69`, `elf.rs:175, 361-368`). *(Note: `elf.rs:363-367` still accepts 4 legacy `HELPER_ABI` hashes, so fixing P2-10 Finding #6's version/bounds checks remains essential if legacy templates are ever mixed with newer codegen.)* |
| 14 | P2-10 #6 | `calcvba-wasm-code::coroutine::enter` host integration (`browser_worker.rs` & JS wrappers) | **PARTIALLY REFUTED** | `calcvba-host/src/browser_worker.rs` runs synchronous `Vm3` via `execute` (does not invoke `coroutine::enter`), so `browser_worker.rs` itself does not trigger JSPI re-entrancy. However, `OwnedSession::reload` (`cache.rs:231-279`) and `Session::drop` (`lib.rs:609`) can drop a parked WASM `Session` outside `coroutine::enter` (**Pass 3 Finding 7**, P2-10 #2/#3). |
| 15 | P2-10 #7 | `defer.rs` static pre-screener soundness vs `lowering.rs` | **PARTIALLY REFUTED** | Confirmed minor admission gaps on unverified IR (`RecordGet`, `LoadProcRef`, `Real` — P2-13 #10) amplified by `JitEngine::compile_image` skipping `verify_program` (**Pass 3 Finding 4**) and `code/ahead.rs` losing `Waiting::Lowered` on batch failure (P2-10 #8). |
| 16 | P2-11 #1 | `calcvba-comhost` -> `calcvba-runtime::class_dispatch` thread affinity (`RPC_E_WRONG_THREAD` before touching TLS) | **VERIFIED** | Verified `invoke_on_interface` (`class_dispatch.rs:1074`), `slot_thunks.rs:452`, `invoke_early_bound_slot` (`class_dispatch.rs:1202`), and `connection_point.rs:368, 426, 468` all check `current_thread_id() != owner_thread` and return `RPC_E_WRONG_THREAD` *before* touching `events::invoke_member`, `SESSION_INVOKER`, or `SESSION`. `type_info_invoke` (`type_info.rs:745`) delegates through `IDispatch::Invoke`. *(Residual off-thread drop UB after owner expiry remains in `compat_release`, P2-09 #1.)* |
| 17 | P2-11 #2 | `calcvba-com::automation` & `late_dispatch` -> `Variant` layout & `adopt_automation_cell` safety | **PARTIALLY REFUTED** | `size_of::<Variant>() == WIRE_SIZE` and `align_of` hold; `adopt_automation_cell` rejects `VT_BYREF`, `VT_RECORD`, `VT_ARRAY \| VT_RECORD`, `VT_UI8`, `VT_LPWSTR`, **except** `VT_ARRAY \| VT_ERROR` (`0x200A`) which `adoptable_vt` falsely accepts while `SafeArrayElementKind` rejects (P2-09 #8). |
| 18 | P2-11 #3 | `automation/events.rs` -> `events::deliver` (`VT_BYREF` escape safety) | **REFUTED** | On normal return, both VM3 (`lib.rs:10227-10269`) and JIT (`events.rs:48-112`) dereference `VT_BYREF` on value reads and pop temporary frames before `sink_invoke` returns. On **panic unwind**, however, `JitEventExecutor::deliver_event` (`events.rs:94-112`) lacks a `Drop` guard, leaving the temporary `JitFrame` (with dangling `VT_BYREF` pointers into the COM server's destroyed `rgvarg`) on `run.frames` after `catch_unwind` at `automation/events.rs:202` (**Pass 3 Finding 3**). |
| 19 | P2-11 #4 | `typed_slots::native_values` -> `plan` invariants & `with_native_callback_sync` contract | **VERIFIED** | `plan::validate` (`plan.rs:72-101`) enforces `count <= MAX_NATIVE_PARAMETERS` and `vtable_slot.is_some()` whenever `!is_dispatch(member)`; `MemberArguments::new` (`planned_slots.rs:25-33`) enforces `alias <= i && aliases[alias] == alias`; `with_native_callback_sync` (`native_callback/sync.rs:43-119`) runs `publish`/`refresh` synchronously on the owning thread and guarantees `refresh` via `CallbackSynchronization::drop` on error or unwind. |
| 20 | P2-11 #5 | `native-template::com_library` -> `calcvba-build::native_com` (`[in]` parameter ownership) | **VERIFIED** | In `calcvba-jit/src/native.rs:900-927`, every owning `ByVal` parameter (`String`, `Object`, `Variant`, `Record`, `Array`) is cloned (`values.copy` / `values.copy_record`) into a local stack slot at procedure entry without mutating or freeing the caller's `[in]` cell. `com_library.rs:736-738` freeing `borrowed` after return is sound. |
| 21 | P2-11 #6 | `windows_vtable` -> `bind_native_runtime_object_result_shared` releases `dispatch` on every `Err` (including poison) | **REFUTED** | `bind_native_dispatch_result_shared` (`windows_runtime_state.rs:889-900`) and `register_app_object_shared` (`:833-841`) return early on `lock_state` poison `Err` *before* taking ownership of `dispatch`, permanently leaking the `IDispatch*` (**Pass 3 Finding 6**). |
| 22 | P2-11 #7 | `windows_runtime_state` lock ordering: no COM `Unadvise`/`Release`/`Invoke` while holding `Mutex<WindowsComClientState>` | **REFUTED** | **8 production paths** in `windows_runtime_state.rs` (`:180, 493, 515, 523, 654, 681, 690, 975, 1048`) and `windows_invoke.rs` (`:3413, 3577`) call live foreign COM methods (`Unadvise`, `Release`, `AddRef`, `GetIDsOfNames`, `GetTypeInfo`) **while holding `MutexGuard<WindowsComClientState>`**, causing same-thread STA deadlock (**Pass 3 Finding 1**). |
| 23 | P2-11 #8 | `calcvba-pe` & `calcvba-aot` -> `calcvba-native-template` (`HELPER_ABI`, relocations, `exe_main.rs` delta) | **VERIFIED** | `calcvba-aot/src/lib.rs:296-304` explicitly rejects non-PC-relative code relocations (`X86PCRel4`/`X86CallPCRel4`/`X86CallPLTRel4`); `calcvba-pe/src/elf.rs:834-835` checks `i32::try_from(delta)` matching `exe_main.rs:51-55` (`wrapping_offset(delta as i32 as isize)`). |
| 24 | P2-12 #1 | `PolicyHost::enter_policy()` coverage across all execution & callback entrypoints and `DetachedPolicies` nesting | **PARTIALLY REFUTED** | `DetachedPolicies` nesting across interleaved coroutines IS sound (`Parked::step` refreshes `PolicyDepth::here()` on every resume at `waiting.rs:119`, and `ProjectedPolicyScope::drop` uses `retain` by `Rc::ptr_eq`). However, `TypedInterpreter` direct APIs (`typed.rs:78-200`), `JitImageSession::invoke_descriptor` `Field` path (`engine.rs:488-535`), and `release_class_instance` (`default_instances.rs:87-97`) omit `enter_policy()` (**Pass 3 Finding 7**). |
| 25 | P2-12 #2 | Owning-thread confinement of `HostObject` (`Rc<ObjectStorage>`) & `PolicyHost` (`Rc<RefCell<AuditState>>`) | **PARTIALLY REFUTED** | `calcvba-service` (`listen.rs`, `run.rs`) and `calcvba-debug-agent` (`hosted.rs`) keep `PolicyHost`/`HostObject` strictly on the owning thread (VERIFIED). However, `SafeArray: Send/Sync` and `ComEventCallbackValue: Send/Sync` violate confinement by allowing `HostObject`/`ObjectRef` to cross threads and race/drop off-thread (P2-09 #1, P2-11 #2). |
| 26 | P2-12 #3 | `HostObject` receiver liveness across `invoke_planned_member` / `invoke_double_slot` | **VERIFIED** | All production callers (`calcvba-rt-abi/src/host_entry/member.rs:621`, `host_entry/value.rs:798`, `calcvba-host-api/src/object/value_slots.rs:184`) retain an owned `HostObject` (`Rc`) in a local variable across the entire callback. |
| 27 | P2-12 #4 | `ProjectRuntimeSession::enter_member_invoker_scope` & `DefaultInstanceAccess` aliasing | **VERIFIED** | `enter_member_invoker_scope` (`engine.rs:725`) has zero production callers (`calcvba-comhost` uses `ComhostSessionInvoker` via `SESSION_INVOKER` instead); `DefaultInstanceAccess` (`default_instances.rs`) is `!Send`/`!Sync` (`Rc`), checks `is_alive()`, and never holds a map borrow across callbacks/releases. *(Note: `comhost` has its own re-entrant `CreateInstance` refusal, **Pass 3 Finding 9**.)* |
| 28 | P2-12 #5 | `Vm3::swap_program` / `debug_programs` teardown order & `Vm3NativeCallbackExecutor` safety | **PARTIALLY REFUTED** | `Vm3` drops `exec` before `debug_programs` (`lib.rs:450, 475`), `DefaultInstanceContext` checks its weak lease, and `Vm3NativeCallbackExecutor` cannot trigger `debug_replace_program`. However, `Vm3NativeCallbackExecutor` inherits `ScopedCallbacks`'s `Box`-move provenance UB (**Pass 3 Finding 5**) and `callback_thunks.rs` re-entrant `&mut` aliasing UB (P2-09 #12). |
| 29 | P2-12 #6 | `AutomationRecord` / `AutomationRecordArray` pointer stability across `Vec<After>` in `declare.rs` | **PARTIALLY REFUTED** | Both `AutomationRecord.words` (`Vec<u64>`) and `AutomationRecordArray.cell` (`Box<VARIANT>`) are heap-allocated, so addresses do not dangle on move into `Vec<After>` (no stack UAF). However, moving `Box<VARIANT>` / `Box<Variant>` by value into `After` and on `Vec` reallocation retags `Box` `Unique`/`noalias` provenance under Stacked/Tree Borrows (**Pass 3 Finding 5**). |
| 30 | P2-12 #7 | `calcvba-excel` `slots.rs` arity & `xlAutoClose` / `WakeWindow` shutdown safety | **PARTIALLY REFUTED** | `udf.rs` / `xll.rs:297-304` keeps `loaded.arguments[index]` matched to `xlfRegister` arity (single-threaded without `$`), and `wake_procedure` (`xll.rs:972`) safely checks `LOADED.try_borrow()`. However, `WakeWindow::waker` holds a raw `HWND` exposed to stale-`HWND` recycling from detached transport threads and permanently sticks `posted = true` if `PostMessageW` returns `0` (**Pass 3 Finding 12**). |
| 31 | P2-13 #1 | `NestedHost(*mut Session<'static>)` (`calcvba-debug-agent`) dropped by `calcvba-vm3` on all exits including panic unwind | **REFUTED** | `Vm3::run_in_frame` (`calcvba-vm3/src/debug.rs:1861-1887`) has no `Drop` guard; a panic unwind leaves `Box<NestedHost(*mut Session<'static>)>` inside `vm.debugger.host` after `Session<'p>` drops (**Pass 3 Finding 2**). |
| 32 | P2-13 #2 | All execution/compilation/packed-IR entrypoints run `verify_program` | **REFUTED** | `CalcImage::from_bytes` and `calcvba-host/src/image.rs::read` (`packed::from_bytes`) DO call `verify()`, **but** `Engine::prepare_image_session` (calls only `validate()`), `Vm3::link`, and `JitEngine::compile_image` skip `verify_program` (**Pass 3 Finding 4**). |
| 33 | P2-13 #3 | `lowering.rs:1139, 4424` embedded raw `CalcProgram` pointers pinned for `CompiledImage` lifetime | **VERIFIED** | Enforced by `CompiledImage<'p>`, `self_cell!` (`calcvba-host/src/cache.rs:64-66`), and process-lifetime pinning in `calcvba-engine/src/engine.rs:1305-1316`. *(Important constraint when fixing P2-12 #4's `Box::leak`: `JitImageSession` must drop before `CompiledImage`, which must drop before `Box<[CalcProgram]>`.)* |
| 34 | P2-13 #4 | Deferred JIT lowering (`defer.rs` -> `code.rs`) never silently falls back to VM3 on `JitError` | **VERIFIED** | Audited all `calcvba-host`, `calcvba-engine`, and `calcvba-service` callers: every `JitError` (including lazy compile/unsupported errors) propagates directly as a JIT error; zero VM3 fallback exists. |
| 35 | P2-13 #5 | `calcvba-service` detached `accept` thread lifecycle & private Unix socket directory (`calcvba-skills/src/service.rs`) | **PARTIALLY REFUTED** | Default launches via `calcvba-skills/src/service.rs:512-533` (`private_dir`) DO enforce a `0o700` owner-only directory. However, `CALCVBA_SERVICE_ENDPOINT` (`service.rs:84-87`) and direct `calcvba-service --listen` bypass `private_dir` with no parent-dir or `SO_PEERCRED` check, and `listen_until_idle` (`listen.rs:121`) leaks the blocked `accept` thread on return (**Pass 3 Finding 10**). |
| 36 | P2-13 #6 | `calcvba-debug-agent` `Options::wake` / `Options::pump` lock ordering & re-entry safety | **PARTIALLY REFUTED** | Re-entrant calls into `Session` from `pump` (`debug_idle`, `call_bound`, `reset`) are cleanly refused by `Session.executing.try_borrow_mut()` (`Error::Reentry`), and `wake` acquires only `pause.lock()` briefly before calling `options.wake` (no lock held across `wake`). However, dropping `SessionDebugger` / `LaunchedDebugger` from inside `pump` silently swallows `detach_debugger()`'s `Err(Error::Reentry)`, leaving the debugger permanently attached (**Pass 3 Finding 9**), and `calcvba-excel`'s `WakeWindow` has the stale-`HWND` / stuck-`posted` bug (**Pass 3 Finding 12**). |
