# Answers to p3-c-calcvba-seams

The review's report: [p3-c-calcvba-seams.md](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md). The numbers count its findings from the top.

## C-01 Same-Thread Re-Entrant `Mutex<WindowsComClientState>` Deadlock Across 8 Live Foreign COM Call Sites

Review: critical, [line 24](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L24). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

References are released, and other components called, only after the lock is let go. The values are taken out first.

## C-02 Cross-Crate Lifetime-Erasure Use-After-Free of `NestedHost(*mut Session<'static>)` Across `calcvba-debug-agent` ↔ `calcvba-vm3::run_in_frame` Unwind Boundary

Review: critical, [line 50](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L50). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

See 12-02: the panic is held until the VM no longer refers to the session.

## C-03 Unwind-Safety Frame-Stack Corruption & Dangling `VT_BYREF` Escape Across `calcvba-com::automation::events` ↔ `calcvba-jit::events::JitEventExecutor::deliver_event`

Review: critical, [line 68](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L68). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

When an event's handler ends in a panic, the frames of the event are taken off the run before the other component's memory goes.

## C-04 Cross-Crate IR Verification Bypass on Public Execution & Compilation Entrypoints (`Engine::prepare_image_session`, `Vm3::link`, `JitEngine::compile_image`)

Review: high, [line 87](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L87). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An image that is given to the engine in memory is now checked too. What our own compiler has just made is not checked again.

## C-05 Stacked/Tree Borrows Provenance Invalidation Across `Box` Move Boundaries (`ScopedCallbacks` in `native_callback.rs` & `Box` Cells in `declare.rs`) and Third `Variant::as_variant_cell_ptr(&self)` Mutation Site

Review: high, [line 108](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L108). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

What native code points at is kept as a raw pointer, so moving its owner does not claim it. The third place now borrows for writing.

## C-06 Poisoned-Mutex COM `IDispatch*` Leaks in `bind_native_dispatch_result_shared` / `register_app_object_shared` and Un-Cleared Rejected `VARIANT` Result Leak in `declare.rs`

Review: high, [line 129](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L129). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Both references are given back, also when the lock was left by a panic or the result is refused.

## C-07 Cross-Crate `PolicyHost::enter_policy()` Coverage Gaps (`TypedInterpreter`, `JitImageSession` Field Path, `release_class_instance`) & Unchecked `OwnedSession::reload` While Parked

Review: high, [line 147](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L147). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Loading a project again is refused while one of its runs waits for its host. The other entries are used by tests and by the compiler, which have no policy to enter.

## C-08 Early-Bound Dual Vtable `slot_thunks` Type Confusion on UDTs Containing Nested `DynamicArray(Record)` Fields

Review: high, [line 168](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L168). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A dynamic array of records inside a record is refused with an error on this route. Translating it is new work that nobody has asked for.

## C-09 `calcvba-comhost` Re-Entrant `CoCreateInstance` Refusal & Deferred `Class_Terminate`, Plus `SessionDebugger::drop` Swallowing Failed `detach_debugger` During Stop Pump

Review: high, [line 184](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L184). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An object that is released between runs is ended at once, and a debugger that is closed during a stop goes when the outermost call ends. Making an object while the same library runs VBA is still refused with a clear error.

## C-10 `calcvba-service` Detached `accept` Thread Leak & Missing Parent-Directory Check on Explicit `CALCVBA_SERVICE_ENDPOINT` / `--listen` Paths

Review: medium, [line 204](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L204). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The folder of the socket is checked for a path of the person's own too. The thread that accepts connections ends with the process.

## C-11 `calcvba-lib` `Like` Operator Performs Unbounded `O(|s| * |p|)` Work and Per-Character Allocations Bypassing `MAX_VBA_STEPS`

Review: medium, [line 219](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L219). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

`Like` keeps one place to come back to and allocates nothing, so a pattern takes at most its length times the text's.

## C-12 `calcvba-excel` `WakeWindow` Stale-`HWND` Recycling Race & Permanent Wakeup Silencing on `PostMessageW` Failure

Review: medium, [line 232](../2026-12-25-baseline-review/pass3/p3-c-calcvba-seams.md#L232). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The window is known to be ours before a message goes to it, and a message that can't be sent is tried again with the next one.
