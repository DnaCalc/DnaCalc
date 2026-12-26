# Pass 2 Deep Correctness & Systems Audit — Slice P2-10: CalcVBA JIT ABI, Coroutines, RT-ABI & WASM Codegen

**Scope:**
- `CalcVBA/crates/calcvba-jit/src/` (`helpers.rs`, `plain.rs`, `runtime.rs`, `code.rs`, `code/ahead.rs`, `code/large.rs`, `waiting.rs`, `coroutine.rs`, `stack_guard.rs`, `typed.rs`, `frameless.rs`, `frameless/{undo,arguments,getter}.rs`, `slices.rs`, `events.rs`, `callbacks.rs`, `consts.rs`, `inline.rs`)
- `CalcVBA/crates/calcvba-rt-abi/src/` (`lib.rs`, `host_entry.rs`, `host_entry/{activation,value,member,aggregate,iteration}.rs`, `class_descriptor.rs`, `termination.rs`, `native_export.rs`, `native_callback.rs`)
- `CalcVBA/crates/calcvba-wasm-code/src/` (`lib.rs`, `coroutine.rs`, `stack.rs`, `body.rs`, `flow.rs`, `bindgen.rs`)

**Summary by Severity:**
- **CRITICAL:** 3
- **HIGH:** 3
- **MEDIUM:** 2
- **LOW:** 2

---

## Findings

### [CRITICAL] 1. Missing unwind guards on 25 `extern "C"` JIT and typed-ABI helpers — Rust panics unwind across Cranelift JIT frames (Undefined Behavior)

- **Locations:**
  - `CalcVBA/crates/calcvba-jit/src/slices.rs:301, 382`
  - `CalcVBA/crates/calcvba-jit/src/helpers.rs:1788, 1823, 1864, 1899, 1904, 1912`
  - `CalcVBA/crates/calcvba-jit/src/plain.rs:375, 392, 557, 572, 590`
  - `CalcVBA/crates/calcvba-rt-abi/src/host_entry/activation.rs:1358, 1382, 1405, 1419, 1440, 1484, 1508, 1561, 1586, 1613`
  - `CalcVBA/crates/calcvba-rt-abi/src/host_entry/value.rs:203`

- **Failure Mechanism:**
  All 25 functions are declared `extern "C"` (not `"C-unwind"`) and called directly by Cranelift-generated native or WebAssembly machine code via `call_indirect` or `PreserveAll` trampolines. Under Rust's `"C"` ABI, any Rust panic unwinding across an `extern "C"` boundary into Cranelift frames is immediate UB / forced abort, terminating the host application (e.g., DNA Calc or Excel) instead of faulting cleanly.
  - **Highest-risk unguarded paths:**
    1. `calcvba-jit/src/slices.rs:301` (`rt_jit_out_of_steps`, invoked through a `CallConv::PreserveAll` Cranelift trampoline built in `keeping_registers` at `slices.rs:398-431`), `slices.rs:382` (`typed_out_of_steps`, called from `typed.rs:558-563`), and `helpers.rs:1912` (`rt_jit_unwind`, calling `slices::pay_for_block(state)` -> `keep_enough` -> `out_of_steps`). All three invoke `out_of_steps()` -> `waiting::park()` (`slices.rs:261`), which calls `waiting::current().expect("a parking scope is on a stack of its own")` (`waiting.rs:157-160`) and `coroutine::park()` -> `.expect("only a coroutine parks")` (`coroutine.rs:77`), as well as `calcvba_hal::wait::*`, `calcvba_rt_abi::seat_fault`, and `calcvba_rt_abi::give_up`. Any panic (e.g., misconfigured parking scope, `RefCell` borrow violation, or OOM/fault-seating panic) unwinds directly into a `PreserveAll` JIT frame.
    2. `calcvba-rt-abi/src/host_entry/activation.rs`: 10 of 11 `extern "C"` helpers omit `crate::with_status` even though `result_drop` (`activation.rs:1542`) in the same file wraps its body in `crate::with_status`, and `slot_write` (`activation.rs:1404`) explicitly documents *"No panic may cross this entry."* Specifically, `slot_write:1405`, `scratch_clear:1419`, `clear_variant:1440`, `result_write:1484`, `result_write_checked:1508`, and `check_object_interface:1613` execute arbitrary `Drop` impls (`Variant`, `HostObject`, `HostEnumerator`, `VbaRecord`, `SafeArray`, `BStr`) and host/COM callbacks (`value.has_interface(iid)` / `resolve_interface(iid)` / `retain_bits`). `slot_read:1358`, `global_read:1382`, `literal_string:1561`, `constant_variant:1586`, and `host_entry/value.rs:203` (`plain_real`) likewise lack unwind guards and null checks.
    3. `calcvba-jit/src/plain.rs`: `rt_jit_release_temps:375` and `rt_jit_clear_temps:392` drop arbitrary frame temporaries (`Variant`, `ObjectRef`, `SafeArray`, `ArrayLock`, `VbaRecord`) without `catch_unwind`; `rt_jit_real_pair:557` performs unchecked indexing `RealStep::ALL[op as usize]` before calling `calcvba_eval::real::pair`; `rt_jit_real:572` and `rt_jit_general:590` dereference `inst` and run pre-dispatch logic outside `status_guard`.
    4. `calcvba-jit/src/helpers.rs`: `rt_jit_settle_slot:1788` dereferences `slot` without a null check and drops the previous `Variant` (`*slot = settled`) outside `catch_unwind`; `rt_jit_reference:1823`, `rt_jit_parameter_cell:1864`, `rt_jit_random:1899`, and `rt_jit_raise_overflow:1904` omit `catch_unwind` (and `rt_jit_reference`/`rt_jit_parameter_cell` omit null checks on `header`/`run`). *(Verification note against Pass 1: 5 of Pass 1's 11 flagged sites in `helpers.rs` are safe — `rt_jit_{add,sub,mul}_currency_to_slot:10209,10221,10233` immediately delegate to `status_guard`-wrapped `checked_currency_to_slot:10245`, and `rt_jit_pack_f32_arg:1978`, `rt_jit_pack_f64_arg:1982`, and `rt_jit_current_line:2293` are non-panicking bit-casts/guarded reads.)*

- **Code Reference:**
  - `calcvba-jit/src/slices.rs:301-315` (`rt_jit_out_of_steps`), `382-393` (`typed_out_of_steps`), `398-431` (`keeping_registers`)
  - `calcvba-jit/src/helpers.rs:1788-1935` (`rt_jit_settle_slot`, `rt_jit_reference`, `rt_jit_parameter_cell`, `rt_jit_random`, `rt_jit_raise_overflow`, `rt_jit_unwind`)
  - `calcvba-jit/src/plain.rs:375-395, 557-598` (`rt_jit_release_temps`, `rt_jit_clear_temps`, `rt_jit_real_pair`, `rt_jit_real`, `rt_jit_general`)
  - `calcvba-rt-abi/src/host_entry/activation.rs:1358-1630`, `calcvba-rt-abi/src/host_entry/value.rs:203-233`

- **Minimal Fix:**
  Wrap every `extern "C"` helper returning `i32` in `status_guard(|| ...)` (in `calcvba-jit`) or `crate::with_status(|| ...)` (in `calcvba-rt-abi`, returning `5` on panic for typed entries where `0` is success and `5` is internal/invalid-call error), and wrap non-`i32` helpers (`rt_jit_out_of_steps`, `rt_jit_settle_slot`, `rt_jit_reference`, `rt_jit_parameter_cell`, `rt_jit_random`, `rt_jit_release_temps`, `rt_jit_clear_temps`, `rt_jit_real_pair`, `rt_jit_real`, `scratch_clear`) in `catch_unwind(AssertUnwindSafe(|| ...))` with safe fallback values (e.g., setting `answer.status = ST_FAULT` in `rt_jit_out_of_steps`, returning `f64::NAN` in `rt_jit_real_pair`/`rt_jit_real`, and using `.get(op as usize)` in `rt_jit_real_pair`). Add null pointer checks on `slot`/`header`/`run`/`raw`/`out`/`inst`.

---

### [CRITICAL] 2. `Coroutine::drop` `force_reset()` and skipped `Parked::drop` leave dangling `exec.proc_invoker` (`&mut bridge_ctx` on freed 8 MiB stack), permanently locked `RefCell<JitSession>`, and leaked VBA/COM resources

- **Locations:**
  - `CalcVBA/crates/calcvba-jit/src/coroutine.rs:62-71`
  - `CalcVBA/crates/calcvba-jit/src/waiting.rs:62-92, 127-143`
  - `CalcVBA/crates/calcvba-jit/src/runtime.rs:293-347, 548-566`
  - `CalcVBA/crates/calcvba-host/src/lib.rs:609-616, 1721-1751`

- **Failure Mechanism:**
  When a resumable JIT run starts via `CompiledImage::invoke_waiting` (`runtime.rs:293-310`) or `invoke_member_waiting` (`runtime.rs:318-347`):
  1. `waiting::start` (`waiting.rs:81`) erases the closure's lifetime via `transmute::<Box<dyn FnOnce() + 'a>, Box<dyn FnOnce()>>(body)` and executes it on a separate 8 MiB `corosensei` stack (native) or JSPI fiber (WASM).
  2. Inside the coroutine stack, the closure holds `session.borrow_mut()` (`RefMut<'_, JitSession<'h>>`, `runtime.rs:307`), and `execute_session_mode` allocates stack-local `bridge_ctx: JitProcInvokeCtx` (`runtime.rs:548-551`) and stores its stack address `(&raw mut bridge_ctx)` into heap-resident `session.exec.proc_invoker` (`runtime.rs:554-560`), relying solely on stack-local `_proc_invoker_registration: ProcInvokerRegistration` (`runtime.rs:566`) to clear `exec.proc_invoker` on drop.
  3. On **native**, if `Parked` is dropped while `!lives()` (`waiting.rs:131-137`, e.g., when a `Session` or `Parked` is owned by a `thread_local!` destroyed during thread exit after `CURRENT`/`EXECUTORS`/`ACTIVE_POLICIES` TLS teardown), OR if a given-up coroutine ever parks again in release builds (`waiting.rs:140` is only a `debug_assert!(self.ended)`):
     - `Parked::drop` does not complete unwinding (`!self.ended`).
     - `Coroutine::drop` (`coroutine.rs:64-68`) executes `unsafe { self.stack.force_reset() }`, immediately discarding and freeing the 8 MiB `DefaultStack` **without running any Rust destructors on that stack**.
     - `ProcInvokerRegistration::drop` never executes, leaving `JitSession.exec.proc_invoker` pointing at the freed 8 MiB stack (**Use-After-Free** if any subsequent teardown/drain invokes `rt_maybe_drain` or `proc_invoker`).
     - `RefMut<JitSession>::drop` never executes, permanently stranding `RefCell<JitSession>` in the mutably-borrowed state (any subsequent borrow panics with `BorrowMutError`).
     - Every `Variant`, `ObjectRef` (COM refcount / `Class_Terminate`), `ArrayLock` (leaving `SAFEARRAY.cLocks > 0` forever and stranding arrays in `orphans`), `BStr`, and `VbaRecord` in `run.frames` is permanently leaked.
  4. On **WASM**, `waiting::available()` returns `false` outside `calcvba_wasm_code::coroutine::enter` (`calcvba-wasm-code/src/coroutine.rs:279-281`). If a `Session<'a>` with a parked JIT run is dropped outside `coroutine::enter` (normal when a JS wrapper drops or GCs a session outside `enter`), `Parked::drop` skips `self.step()`, and `calcvba_wasm_code::coroutine::Coroutine` has no `Drop` impl: the JSPI fiber (~3.3 MiB of `RustStack` + `Spare`) and the lifetime-erased `Rc<CompiledImage<'a>>`/`Rc<RefCell<JitSession<'a>>>` closure (carrying `&'a CalcProgram` and `&'a dyn HostServices`) leak indefinitely past `'a` via the unsettled `ended` JS closure (`calcvba-wasm-code/src/coroutine.rs:203`).

- **Code Reference:**
  - `calcvba-jit/src/runtime.rs:306-309` (`session.borrow_mut()` inside coroutine), `548-566` (`bridge_ctx` + `ProcInvokerRegistration`)
  - `calcvba-jit/src/waiting.rs:80-82` (lifetime `transmute`), `127-143` (`Parked::drop` + `debug_assert!(self.ended)`)
  - `calcvba-jit/src/coroutine.rs:62-71` (`force_reset()`)

- **Minimal Fix:**
  1. Detach `exec.proc_invoker` on `waiting::park()` and reattach on resume (just as `EXECUTORS` is detached), OR store `JitProcInvokeCtx` inside `Shared` / clear `exec.proc_invoker` in `Parked::drop` via `shared.run` whenever `!self.ended` before `Coroutine::drop` runs `force_reset()`.
  2. Replace `debug_assert!(self.ended)` in `Parked::drop` (`waiting.rs:140`) with a bounded loop (or explicit abort/clear of `exec.proc_invoker`) so release builds never silently `force_reset()` a stack that still holds live external pointers.
  3. On WASM, document and enforce that `Session::drop` / `Parked::drop` rejects/aborts or resolves `segment.wake` to a cancellation sentinel if dropped while parked, and release `segment.compiled`/`segment.rust` on drop once no JSPI resumption can occur.

---

### [CRITICAL] 3. Wasm JSPI trap permanently corrupts `__stack_pointer` (`sp`), `found`, `CURRENT`, `RUST`, and `REGION`; microtask `enter()` re-entrancy collides on shared `found` and `REGION`

- **Locations:**
  - `CalcVBA/crates/calcvba-wasm-code/src/coroutine.rs:200-223, 285-294, 302-317, 334-355, 368-446`

- **Failure Mechanism:**
  1. **Trap corrupts `__stack_pointer` and permanently poisons TLS/shadow-stack state:**
     The hand-encoded Wasm glue function `run(segment, top)` (`coroutine.rs:422-435`) switches Rust's linear-memory `__stack_pointer` (`global 0`, `sp`) onto a heap-allocated `RustStack`:
     ```wat
     global.get $sp
     global.set $found
     local.get 1          ;; RustStack top
     global.set $sp
     local.get 0          ;; segment
     i32.const body_place
     call_indirect 0 2    ;; calls run_body(segment)
     global.get $found    ;; SKIPPED ON ANY TRAP
     global.set $sp       ;; SKIPPED ON ANY TRAP
     ```
     On `wasm32`, any Rust panic (`panic = "abort"` -> Wasm `unreachable`), integer division trap, OOB memory access, or compiled shadow-stack overflow (`body.rs:708`) traps out of `run_body` (`coroutine.rs:285-292`):
     - `segment.leave()` (`:290`) is never executed, leaving `CURRENT = Some(segment)`, `RUST = Some(segment.rust.ends())`, and `REGION` still exchanged to `segment.compiled` (`Spare`).
     - `glue.run`'s epilogue `global.set $sp (global.get $found)` (`:432-433`) is never executed. `WebAssembly.promising(glue.run)` catches the Wasm trap and returns a rejected JS `Promise` back into Rust (`start()` at `:202` or `enter()` at `:343`) while global `__stack_pointer` still points inside the trapped coroutine's `RustStack` (if the trap was a `RustStack` overflow, subsequent Rust calls in `start()` / `enter()` immediately corrupt linear-memory heap metadata below `RustStack`).
     - In `enter()` (`:347-354`), `then.call1(&ended, &done)` attaches **only** `onFulfilled` (no `onRejected` callback). When `ended` rejects, `done` is never invoked (leaking the `Closure::once_into_js` and `RustStack`), `CURRENT` remains `Some(E)` permanently, and every subsequent `enter()` call hits `if outer.is_some()` (`:336`) and silently disables JSPI for the rest of the page/worker lifetime.
  2. **Microtask `enter()` re-entrancy collides on global `found` and `REGION`:**
     `enter()` documents (*"microtasks may come before"*, `:329`) that JS microtasks can run while `enter()` is suspended on JSPI. During `Coroutine::resume()` (`:308`) and `park()` (`:323`), `CURRENT` is set to `None` (`outer.leave()` / `segment.leave()`) across the suspending JSPI call. If any queued JS microtask calls `enter(body2)` during that suspended window, `CURRENT.take()` returns `None`, bypassing the `outer.is_some()` re-entrancy guard (`:336`). `enter(body2)` then invokes `glue.run`, overwriting the single global `found` (`global 1`) and executing on the same global `REGION` compiled shadow stack (`enter` passes `compiled: None` at `:342`), corrupting both runs' stacks.

- **Code Reference:**
  - `calcvba-wasm-code/src/coroutine.rs:285-294` (`run_body`), `302-317` (`Coroutine::resume`), `334-355` (`enter`), `368-446` (`glue`)

- **Minimal Fix:**
  1. Export a tiny `restore_sp` helper (or save/restore `sp` via a JS `try { ... } finally { sp.value = savedSp; }` wrapper around `WebAssembly.promising` / `glue.run`) so traps cannot leave `__stack_pointer` on a dead `RustStack`.
  2. Attach a `finally`/rejection cleanup handler in both `start()` and `enter()` (`then.call2(&ended, &done, &on_reject)`) that unconditionally restores `CURRENT`, `RUST`, `REGION` (calling `segment.leave()` if still arrived), and `sp`.
  3. Track an explicit `IN_ENTER: Cell<bool>` flag (distinct from `CURRENT`, kept `true` across JSPI suspension until `enter()`'s promise settles) so microtasks calling `enter()` while another `enter()` is suspended cannot re-enter `glue.run` or overwrite `found`/`REGION`.

---

### [HIGH] 4. Incomplete TLS isolation across parked coroutines (`waiting.rs:169-185`) and missing TLS restoration during `Session::drop`

- **Locations:**
  - `CalcVBA/crates/calcvba-jit/src/waiting.rs:169-185`
  - `CalcVBA/crates/calcvba-automation/src/bstr.rs:15`
  - `CalcVBA/crates/calcvba-automation/src/oleaut.rs:600`
  - `CalcVBA/crates/calcvba-com/src/route.rs:118-119`
  - `CalcVBA/crates/calcvba-hal/src/output_tap.rs:24`
  - `CalcVBA/crates/calcvba-host-api/src/invocation.rs:54`
  - `CalcVBA/crates/calcvba-host/src/lib.rs:609-639`

- **Failure Mechanism:**
  When `waiting::park()` suspends a JIT coroutine, it detaches and reattaches only 3 TLS groups (`waiting.rs:171-177`):
  1. `PolicyDepth` (`ACTIVE_POLICIES` + `calcvba_com::access_policy::SCOPES`)
  2. `calcvba_runtime::events::EXECUTORS`
  3. `calcvba_hal::wait::{ALLOWED, PARKING}`
  
  Of the remaining 23+ production `thread_local!` slots in the workspace, multiple mutable per-run TLS slots remain active or unisolated across coroutine switches when two sessions (or host code and a parked session) interleave on the same owning VBA thread:
  - `calcvba-automation/src/bstr.rs:15` (`BUILT_ON_THREAD`): On non-Windows hosts, if Session A calls `SetLastError 5`, parks at a `slices` boundary or waiting host call without building a string, and Session B executes and allocates a `BStr`, `BUILT_ON_THREAD` becomes `true`; when Session A resumes and invokes a `Declare`, `take_built_on_thread()` sees `true` and falsely resets Session A's `Err.LastDllError` to `0`.
  - `calcvba-automation/src/oleaut.rs:600` (`THREAD_ERROR_INFO`): Non-Windows `SetErrorInfo`/`GetErrorInfo` COM error object is overwritten or consumed by any interleaved COM call on the thread while Session A is parked.
  - `calcvba-com/src/route.rs:118-119` (`ROUTE`, `SERVER`): COM dispatch route/server diagnostics leak across interleaved parked runs.
  - `calcvba-hal/src/output_tap.rs:24` (`OUTPUT_TAPS`) and `calcvba-host-api/src/invocation.rs:54` (`ACTIVE_FRAME`): Any output tap or invocation frame pushed on a coroutine stack stays globally active on the thread while parked, capturing output or exposing stale host invocation metadata to unrelated runs on the same thread.
  - `calcvba-host/src/lib.rs:609-639`: `Session` relies on default field drop order (dropping `self.parked` first) and has no custom `Drop` impl, whereas `Session::run_waiting` (`lib.rs:1759-1761`) and `Session::cancel_waiting` (`lib.rs:1729-1732`) explicitly enter `ansi::enter_codepage(...)` and `self.object_owner.borrow().enter()` (which also switches `calendar::CURRENT`). Dropping a parked `Session` directly unwinds the coroutine under whatever ambient `CURRENT_OWNER`, `ACTIVE_CODEPAGE`, and `calendar::CURRENT` happen to be set on the thread. Direct callers of `pub unsafe fn CompiledImage::invoke_waiting` (`runtime.rs:293`) get no automatic TLS isolation for these slots either.

- **Code Reference:**
  - `calcvba-jit/src/waiting.rs:169-185` (`park`)
  - `calcvba-host/src/lib.rs:609-639` (`Session` has no `Drop` impl), `1729-1732` (`cancel_waiting`), `1759-1761` (`run_waiting`)

- **Minimal Fix:**
  Save/swap `BUILT_ON_THREAD`, `THREAD_ERROR_INFO` (on non-Windows), `ROUTE`/`SERVER`, `OUTPUT_TAPS` depth, and `ACTIVE_FRAME` in `waiting::park()` alongside `PolicyDepth`/`events`/`wait`, and add an `impl Drop for Session<'_>` that enters `codepage` and `object_owner` (mirroring `cancel_waiting`) before dropping `self.parked`.

---

### [HIGH] 5. Wasm compiled shadow stack (`REGION.pointer`) permanently leaks on any Wasm trap, and `stack_in_memory()` has unchecked subtraction underflow

- **Locations:**
  - `CalcVBA/crates/calcvba-wasm-code/src/body.rs:693-717, 1024-1030`
  - `CalcVBA/crates/calcvba-wasm-code/src/stack.rs:124-153`

- **Failure Mechanism:**
  1. Every compiled Wasm function with stack slots, calls, or `GetStackPointer` decrements the thread-local shadow stack pointer `REGION.pointer` by `frame_size` in its prologue (`body.rs:711-716`) and only restores `REGION.pointer` immediately before `Opcode::Return` (`body.rs:1024-1029`). Because Wasm traps (`body.rs:708, 749, 1034, 1099`, `i32.div_s`, OOB, or Rust helper panic) bypass function epilogues, every trapped call permanently leaks the sum of all active compiled frames' `frame_size`s from the fixed ~2.3 MiB `REGION` shadow stack (`SIZE = 680 KiB * 3 + 256 KiB` at `stack.rs:15-21`). Repeated trapped runs eventually exhaust `REGION`, causing all future VBA invocations in the browser worker/page to fail permanently with Error 28 or trap at `body.rs:708`.
  2. In `calcvba-wasm-code/src/stack.rs:124-129`:
     ```rust
     fn stack_in_memory() -> (usize, usize) {
         let (low, high) = RUST.get().unwrap_or_else(main_stack);
         let marker = 0u8;
         let here = std::ptr::addr_of!(marker) as usize;
         (high - here, here - low)
     }
     ```
     If `here` is outside `[low, high]` (e.g., after a trap left `RUST` stale as in Finding 3, or if Rust's stack slightly crosses `low`), `high - here` or `here - low` underflows: panicking in debug builds, or wrapping to `~usize::MAX` in release builds so `left < RESERVE` (`stack.rs:146`) falsely evaluates to `false` and `region.low.get() as usize + RESERVE + (used + used / 4) * SCALE` (`stack.rs:149`) wraps around, completely disabling the stack-overflow guard!

- **Code Reference:**
  - `calcvba-wasm-code/src/body.rs:693-717` (prologue), `1024-1030` (epilogue)
  - `calcvba-wasm-code/src/stack.rs:124-153` (`stack_in_memory`, `bounds`)

- **Minimal Fix:**
  1. Record `REGION.pointer` in an RAII guard around every top-level Wasm JIT invocation (or restore `REGION.pointer` in the JSPI/entry rejection handler) so trapped calls never permanently leak shadow stack space.
  2. In `stack_in_memory()`, use checked/saturating arithmetic: if `here < low || here > high`, return `(usize::MAX, 0)` (forcing `bounds()` to return `limit = usize::MAX`), and use `saturating_add`/`saturating_mul` in `bounds()` (`stack.rs:149`).

---

### [HIGH] 6. Unbounded raw-pointer binary decoder in `calcvba-rt-abi::decode_native_class_metadata`: unconditional 4-byte OOB read on legacy/truncated buffers, unchecked OOM allocations, and silent empty-spec fallback on unknown versions

- **Locations:**
  - `CalcVBA/crates/calcvba-rt-abi/src/class_descriptor.rs:1185-1390`

- **Failure Mechanism:**
  `decode_native_class_metadata(metadata: *const u8, has_initialize: bool, has_terminate: bool)` (`class_descriptor.rs:1310-1314`) reads a binary schema through `Cursor { at: *const u8 }` with **no buffer length parameter, no null check, and no bounds checks**:
  1. **Unconditional OOB read on v0/legacy buffers:** After reading `field_kinds`, line 1334 executes `let magic = cursor.bytes(4);` unconditionally. Any legacy v0 metadata buffer (which ends right after `field_kinds` without `NATIVE_METADATA_MAGIC`) or truncated buffer causes a 4-byte out-of-bounds read via `std::slice::from_raw_parts(self.at, 4)`.
  2. **Unchecked `Vec::with_capacity` allocations:** Lines 1275, 1323, 1327, 1375 allocate `Vec::with_capacity(cursor.u32() as usize)` directly from untrusted/corrupted bytes without bounding against remaining input length.
  3. **Silent degradation violating honesty invariant:** Lines 1340-1367 check `if !(NATIVE_METADATA_VERSION_V1..=NATIVE_METADATA_VERSION).contains(&version)` and, instead of returning a `Result::Err` refusal, **silently return a `RuntimeClassSpec` with empty `fields`, `methods`, `implemented_interfaces`, and `events`**. If a compiled native image/template has a newer metadata version than the runtime template, every class silently loses all its members and events at runtime instead of failing with a typed ABI mismatch error.

- **Code Reference:**
  - `calcvba-rt-abi/src/class_descriptor.rs:1185-1303` (`Cursor`), `1310-1367` (`decode_native_class_metadata`)

- **Minimal Fix:**
  Pass `(metadata: *const u8, len: usize)` (or prepend total byte length in `encode_native_class_metadata`), construct a checked `&[u8]` slice (rejecting null), bounds-check every cursor read and pre-allocation against remaining bytes, and return `Result<(Vec<(i32, u32)>, RuntimeClassSpec), String>` that fails explicitly on unknown/unsupported metadata versions instead of returning an empty spec.

---

### [MEDIUM] 7. `calcvba-jit/src/plain.rs`: missing null-data check in `rt_jit_plain_any_element`, unchecked `count` in `rt_jit_plain_library`, and partial mutation on panic/decline in `rt_jit_plain_reference`

- **Locations:**
  - `CalcVBA/crates/calcvba-jit/src/plain.rs:857-908, 1275-1316, 1319-1360`

- **Failure Mechanism:**
  1. **`rt_jit_plain_any_element` (`plain.rs:1355-1356`):** Reads `data = descriptor.add(layout::DATA).cast::<*const u8>().read()` and passes `data` directly to `element_at(vartype, data, position)` without checking `if data.is_null() { return None; }` (whereas `rt_jit_plain_for_each` at `plain.rs:1439` explicitly guards `if data.is_null() { return None; }`). For any 0-dimensional or null-`pvData` `SAFEARRAY` (`count == 0`, `cDims == 0`), the loop executes 0 times and `element_at` dereferences `data == null`.
  2. **`rt_jit_plain_library` (`plain.rs:866-903`):** Copies up to `MAX_LIBRARY_ARGUMENTS` (`6`) entries via `views.iter_mut().zip(args)`, but never checks `if count > MAX_LIBRARY_ARGUMENTS { return DECLINED; }` before passing `count` to `std::slice::from_raw_parts(views.as_ptr().cast(), count)` (`:893`) and `rt_lib_invoke_with_policy(..., count, ...)` (`:902`). Currently mitigated only by `inline.rs:2712` checking `args.len() <= MAX_LIBRARY_ARGUMENTS` at codegen time; any direct or future caller passing `count > 6` causes an out-of-bounds stack read of uninitialized memory.
  3. **`rt_jit_plain_reference` (`plain.rs:1289-1313`):** Writes `*slot = ...` (`:1291`) and drops existing `frame.ref_locks` (`:1307`) before acquiring new `ArrayLock`s (`:1309-1310`). If `VbaRecord::view` or `Vec::push` panics, `answered` catches it and returns `DECLINED`, violating `plain.rs`'s documented invariant (*"answers `DECLINED` with nothing changed"*).

- **Code Reference:**
  - `calcvba-jit/src/plain.rs:866-903` (`rt_jit_plain_library`), `1289-1313` (`rt_jit_plain_reference`), `1355-1356` (`rt_jit_plain_any_element`)

- **Minimal Fix:**
  Add `if data.is_null() { return None; }` at `plain.rs:1356`; add `if count > MAX_LIBRARY_ARGUMENTS { return DECLINED; }` at `plain.rs:867`; and stage new `ArrayLock`s and the new `Variant` before mutating `*slot` and `frame.ref_locks` in `rt_jit_plain_reference`.

---

### [MEDIUM] 8. Partial-state corruption in `NativeCode::generate_reached`: `Waiting::Lowered` entries are removed permanently before compilation/finalization succeeds

- **Locations:**
  - `CalcVBA/crates/calcvba-jit/src/code/ahead.rs:98-121, 232-291`

- **Failure Mechanism:**
  In `NativeCode::generate_reached`, lines `101-106` remove `Waiting::Lowered(lowered)` from `self.waiting` immediately while building `jobs` (unlike `Waiting::Body(id)`, which it re-inserts at line `103`). If `self.run(&jobs)?` (`:119`) fails (e.g., worker thread `importing_module` failure) or `self.with_module(|module| module.finalize_definitions())?` (`:272`) fails (e.g., executable memory allocation failure or Wasm instantiation failure), the removed `Waiting::Lowered` procedures are never restored to `self.waiting`, never marked `Waiting::Failed`, and never written to `self.entries`. Any subsequent call to those procedures hits line `107-111` and permanently fails with `"procedure X of program Y has no code"` instead of retrying or surfacing the real error.

- **Code Reference:**
  - `calcvba-jit/src/code/ahead.rs:101-114` (`waiting.remove`), `119-120` (`self.run`, `self.publish`), `272` (`finalize_definitions`)

- **Minimal Fix:**
  On failure in `generate_reached` / `publish`, record `Waiting::Failed(err.to_string())` (or restore unconsumed `Work::Lowered` items back into `self.waiting`) for every job in the batch that was not published into `self.entries`.

---

### [LOW] 9. `clear_current_statement_temps` drops temporary `Variant`s before releasing `frame.ref_locks`

- **Locations:**
  - `CalcVBA/crates/calcvba-jit/src/runtime.rs:1770-1780` (cf. `calcvba-jit/src/code.rs:685-689`)

- **Failure Mechanism:**
  `JitRun::recycle` (`code.rs:685-689`) carefully drops `frame.ref_locks` and `frame.loop_locks` *before* resetting `frame.locals`/`frame.temps` (*"An array is let go before it is freed"*). In contrast, `clear_current_statement_temps` (`runtime.rs:1775-1779`) drops `frame.temps[first_temp..]` first and only retains/drops `frame.ref_locks` afterward. When a temporary holds a `SafeArray` locked by a `MakeRef` temp `>= first_temp`, `SafeArray::drop` sees `c_locks > 0` and parks the descriptor in the process-global `Mutex<Vec<Orphan>>` (`calcvba-automation/src/safe_array.rs:3458-3463`), immediately followed by `ArrayLock::drop` acquiring the global mutex again to remove and destroy it. While `orphans` prevents UAF, reversing lines 1775-1779 eliminates unnecessary global mutex contention and matches `recycle`'s invariant.

- **Code Reference:**
  - `calcvba-jit/src/runtime.rs:1774-1780` vs `calcvba-jit/src/code.rs:685-689`

- **Minimal Fix:**
  Move `frame.ref_locks.retain(|(temp, _)| *temp < first_temp);` above the `for slot in frame.temps.iter_mut().skip(first_temp)` loop in `clear_current_statement_temps`.

---

### [LOW] 10. `calcvba-wasm-code/src/body.rs:1353-1361`: narrow `Srem` (`I8`/`I16`) silently diverges from Cranelift trap semantics on `INT_MIN % -1`

- **Locations:**
  - `CalcVBA/crates/calcvba-wasm-code/src/body.rs:1353-1361`

- **Failure Mechanism:**
  `calculate_op` rejects `op == Sdiv && is_narrow(ty)` (`body.rs:1357-1359`) because Wasm `i32.div_s` on sign-extended `i8`/`i16` does not trap on `INT_MIN / -1`, whereas Cranelift IR defines `sdiv` on `I8`/`I16` to trap on `INT_MIN / -1`. However, Cranelift IR equally defines `srem` on `I8`/`I16` to trap on `INT_MIN % -1`, while `body.rs:1357` omits `Srem`, emitting `i32.rem_s` which silently yields `0` instead of trapping.

- **Code Reference:**
  - `calcvba-wasm-code/src/body.rs:1353-1361`

- **Minimal Fix:**
  Change line 1357 to `if matches!(op, Sdiv | Srem) && is_narrow(ty) { return Err("a signed division or remainder of narrow integers".into()); }`.

---

## Verified Non-Issues (Audited & Cleared)

- **`calcvba-jit/src/plain.rs:857-910` (`rt_jit_plain_library`) for `Join`:** Verified `calcvba-lib/src/pure.rs:866-916` (`pure::join`) only uses pure `string_units(&element)` coercion and never invokes object default members or re-enters VBA, so bitwise `MaybeUninit<Variant>` views of `args` cannot be invalidated mid-call by re-entrant array mutation.
- **`calcvba-jit/src/frameless.rs:933-947` (`lose_patience`):** Verified `lowering.rs:117-124` allocates `2 * program.funcs.len()` `Cell<usize>` entries in `frameless_entries`, so indexing `+ program.funcs.len() * size_of::<usize>()` is strictly in-bounds.
- **`calcvba-jit/src/inline.rs:3749-3789` (`expected_receiver`):** Verified the vtable comparison at offset 0 happens and branches away before reading `layout.class` or `layout.program`, so foreign COM objects are never read past offset 0.
- **`calcvba-jit/src/helpers.rs:4942-4946` (`rt_jit_declare_call_to_slot`):** Verified `let _wait = calcvba_hal::wait::scope(false);` wraps `host.dynlink().invoke_declare(...)`, preventing `AddressOf` callbacks from parking across native C stack frames.
- **`calcvba-jit/src/waiting.rs:195-214` (`give_up_nested`):** Verified `run.parked` pushes innermost-first and `for parked in left { drop(parked); }` drops innermost-first while `deliver` pops outermost-first.
- **`calcvba-wasm-code/src/body.rs:162-172` (`padded`):** Verified 5-byte LEB128 encoding handles signed 32-bit addresses including `>= 0x8000_0000` for `i32.const` and unsigned indices `< 2^28` for `call`/`call_indirect`.
- **`calcvba-rt-abi/src/lib.rs` (70 `extern "C"` shims):** Verified all 70 production `rt_*` shims in `lib.rs` are guarded by `with_status` (directly or via `compare_declared_values` / `rt_lib_invoke_with_policy`).

---

## Cross-Crate Assumptions (For Pass 3 Verification)

1. **`calcvba-jit::waiting::start` & `CompiledImage::invoke_waiting` / `invoke_member_waiting` lifetime contract (`waiting.rs:60-61, 81`, `runtime.rs:290-347`):**
   - Assumes every caller holding a `Parked` (specifically `calcvba-host/src/lib.rs:612` `Session.parked` and `calcvba-host/src/automatic_session.rs`) drops or finishes `Parked` *before* the borrowed `Module`, `CalcProgram`s, `HostServices`, `CompiledImage`, and `JitSession` are dropped or mutated, AND never leaks `Parked` while reusing `JitSession` (since `session.borrow_mut()` lives on the parked coroutine stack). Pass 3 must verify `automatic_session.rs` and all `Session` / `OwnedSession` callers (including `calcvba-engine`, `calcvba-comhost`, `calcvba-service`, `calcvba-debug-agent`).
2. **Owning-thread affinity of `CompiledImage`, `JitSession`, `NativeCode`, `WasmModule`, and `Activation`:**
   - `calcvba-jit` (`NativeCode`, `MemberSite` `Cell`s, `Literals`, `Coroutine`, `waiting`) and `calcvba-rt-abi` (`ExecState`, `RawExecState`, `RawActivation`) assume single-thread execution on the owning VBA thread with no concurrent cross-thread access. Only `calcvba-jit/src/code/ahead.rs:207-224` and `code/large.rs:181-184` spawn compiler worker threads, assuming `Later` / `CalcProgram` / `TargetIsa` / `Literals` (with empty cells until `Literals::finish()`) touch zero runtime TLS or `CompatObjectBase` state. Pass 3 must verify `calcvba-engine` (`engine.rs:1305-1316` `Box::leak`), `calcvba-comhost`, `calcvba-native-template`, and `calcvba-service` never share `CompiledImage` or invoke `RawExecState` across threads.
3. **`calcvba-rt-abi::host_entry::Activation` canonical global store lease (`activation.rs:163-167`):**
   - Assumes the host (`calcvba-host/src/typed_stack.rs`, `calcvba-host/src/lib.rs`) never reallocates, resets, or concurrently mutates the session's `Vec<Variant>` globals while any `Activation` holds `raw.globals: *mut Variant`, and never moves a parent `Activation` in memory while child `Activation`s hold `Alias { frame: *mut RawActivation }` pointers into it.
4. **`calcvba-jit` `Callbacks` native stack assumption (`callbacks.rs:114-188`):**
   - Assumes synchronous `Declare` `AddressOf` callbacks execute on the same native stack as the caller (no `OnThisStack::enter(run)` is performed in `run_callback`), and that foreign C code respects the `HostPolicy::synchronous_native_callbacks` contract by never storing or invoking the thunk pointer after the `Declare` call returns. Pass 3 must verify `calcvba-hal/src/adapters/standard/dynlink.rs` and `calcvba-runtime/src/callback_thunks.rs` uphold this contract.
5. **`calcvba-rt-abi::decode_native_class_metadata` caller contract (`class_descriptor.rs:1309-1314`):**
   - Assumes every caller (`calcvba-native-template`, `calcvba-pe`, `calcvba-build`) emits matching `NATIVE_METADATA_VERSION` bytes from `encode_native_class_metadata` with valid trailing magic and never passes truncated/untrusted bytes. Pass 3 must verify all template/AOT callers and `HELPER_ABI` version checks.
6. **`calcvba-wasm-code::coroutine::enter` host integration (`coroutine.rs:334-355`):**
   - Assumes `calcvba-host/src/browser_worker.rs` and JS host wrappers invoke `enter()` with `--export=__stack_pointer` and `--growable-table`, never re-enter `enter()` from microtasks while a JSPI promise is pending, and never drop a parked `Session` outside `enter()`. Pass 3 must verify `browser_worker.rs` and JS glue scripts.
7. **`calcvba-jit/src/lowering/defer.rs` soundness assumption (`code.rs:1-5`):**
   - `NativeCode` assumes `defer.rs`'s static pre-screener is never wider than `lowering.rs`; any mismatch turns an upfront compile refusal into a runtime `JitError::Compile` (`ST_ABORT`) at first call, which also interacts with `code/ahead.rs` batch failure handling (Finding 8).
