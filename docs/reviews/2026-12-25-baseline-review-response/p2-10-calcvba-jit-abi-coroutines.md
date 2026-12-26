# Answers to p2-10-calcvba-jit-abi-coroutines

The review's report: [p2-10-calcvba-jit-abi-coroutines.md](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md). The numbers count its findings from the top.

## 10-01 Missing unwind guards on 25 `extern "C"` JIT and typed-ABI helpers — Rust panics unwind across Cranelift JIT frames (Undefined Behavior)

Review: critical, [line 18](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L18). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A panic in one of these helpers ends the program in a defined way: Rust 1.81 and later stop at the border and never unwind through compiled code. The causes that the review names further down are repaired with 10-06 and 10-07.

## 10-02 `Coroutine::drop` `force_reset()` and skipped `Parked::drop` leave dangling `exec.proc_invoker` (`&mut bridge_ctx` on freed 8 MiB stack), permanently locked `RefCell<JitSession>`, and leaked VBA/COM resources

Review: critical, [line 46](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L46). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A run that waits is now ended before its stack goes: its code is told that it was given up, and what it owns is let go in order. Only when the thread itself ends, or when a run waits again although it was given up, is the stack kept for good. In a browser, a run that is dropped still keeps its stack: the browser gives no way to unwind it, and the page ends with it.

## 10-03 Wasm JSPI trap permanently corrupts `__stack_pointer` (`sp`), `found`, `CURRENT`, `RUST`, and `REGION`; microtask `enter()` re-entrancy collides on shared `found` and `REGION`

Review: critical, [line 78](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L78). **True; left as it is, with the reason.**

In a browser a trap ends the WebAssembly instance's work for good: Rust's own state is not usable after it, whatever this library puts back. The host starts a new worker after a trap. The second part, two runs entering at the same moment, does not happen: a browser runs one piece of the page's code at a time, and each entry leaves before the next starts.

## 10-04 Incomplete TLS isolation across parked coroutines (`waiting.rs:169-185`) and missing TLS restoration during `Session::drop`

Review: high, [line 114](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L114). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

What must follow a run is followed: when a session ends, a waiting run is ended with that session's objects and code page around it. Whether a run built a string since its last `Declare` is no longer taken from another run. The other thread-wide values that the review lists belong to the thread and not to a run, so they are right as they are.

## 10-05 Wasm compiled shadow stack (`REGION.pointer`) permanently leaks on any Wasm trap, and `stack_in_memory()` has unchecked subtraction underflow

Review: high, [line 147](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L147). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The subtraction can't go below zero any more. The place lost after a trap goes with the instance (see 10-03).

## 10-06 Unbounded raw-pointer binary decoder in `calcvba-rt-abi::decode_native_class_metadata`: unconditional 4-byte OOB read on legacy/truncated buffers, unchecked OOM allocations, and silent empty-spec fallback on unknown versions

Review: high, [line 176](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L176). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Metadata without the mark, or of a version this runtime does not know, is refused with error 51 and not read further. The decoder for the format from before the mark is gone: the encoder has always written the mark.

## 10-07 `calcvba-jit/src/plain.rs`: missing null-data check in `rt_jit_plain_any_element`, unchecked `count` in `rt_jit_plain_library`, and partial mutation on panic/decline in `rt_jit_plain_reference`

Review: medium, [line 195](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L195). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An array without data gives nothing, the number of arguments is checked, and everything that can fail comes before the first change.

## 10-08 Partial-state corruption in `NativeCode::generate_reached`: `Waiting::Lowered` entries are removed permanently before compilation/finalization succeeds

Review: medium, [line 213](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L213). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Procedures that were taken out and then failed are marked as failed, so a later call says why it has no code.

## 10-09 `clear_current_statement_temps` drops temporary `Variant`s before releasing `frame.ref_locks`

Review: low, [line 229](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L229). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The array is let go first, as in the other place.

## 10-10 `calcvba-wasm-code/src/body.rs:1353-1361`: narrow `Srem` (`I8`/`I16`) silently diverges from Cranelift trap semantics on `INT_MIN % -1`

Review: low, [line 245](../2026-12-25-baseline-review/pass2/p2-10-calcvba-jit-abi-coroutines.md#L245). **Not a fault.**

The compiler never makes a remainder of 8 or 16 bits: VBA's `Mod` works on 32 or 64 bits, and VBA's own answer for the smallest number `Mod -1` is 0.
