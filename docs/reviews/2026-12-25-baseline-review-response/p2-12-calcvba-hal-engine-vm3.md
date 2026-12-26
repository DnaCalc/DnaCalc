# Answers to p2-12-calcvba-hal-engine-vm3

The review's report: [p2-12-calcvba-hal-engine-vm3.md](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md). The numbers count its findings from the top.

## 12-01 Stacked/Tree Borrows Aliasing UB in `Vm3::debug_watches` (`Box<CalcProgram>` Invalidated by `&mut self`)

Review: critical, [line 18](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L18). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The debugger keeps a watch's program behind a pointer that claims no sole access, and it stays there while the watch runs.

## 12-02 Panic-Unwind Use-After-Free in `Vm3::run_in_frame` (`&'h CalcProgram` Lifetime Extension)

Review: critical, [line 23](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L23). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A panic is held until the VM is as it was before the call. Only then does it go on to the caller, which frees the program.

## 12-03 Symlink Sandbox Escape via `FSO.CopyFile` / `MoveFile` / `CopyFolder` Trailing-Separator & Wildcard Destinations

Review: critical, [line 28](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L28). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The name of the target goes through the same rules as its folder, so a link of that name can't lead outside the mapped drive. Copying a folder does not follow links in it.

## 12-04 Unconditional `Box::leak` of `CalcProgram`, `HostServices`, and Executable `CompiledImage` JIT Pages in `Engine::prepare_image_session`

Review: critical, [line 33](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L33). **True; left as it is, with the reason.**

This is true and known: a loaded program stays in memory until the process ends, because compiled code, callbacks and COM objects can point into it. It costs memory each time a project is loaded again. Freeing it needs an owner that all of these share, which is a change of design and no repair.

## 12-05 Unconditional Null-Pointer UB in `calcvba_run_source` WASM FFI Export

Review: high, [line 46](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L46). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A null pointer gives an empty result.

## 12-06 Re-entrant `RefCell::borrow_mut()` Panic & Missing `catch_unwind` Across All `calcvba-excel` C-ABI / XLL Exports

Review: high, [line 51](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L51). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The entry is taken out before the code runs, so VBA that calls back into the library finds the table free. A panic ends the program in a defined way (09-02).

## 12-07 VBA Source-Code Injection in `calcvba_run` / `CALCVBA.RUN` Driver Template

Review: high, [line 56](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L56). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The module and the entry must be VBA names before they go into the source.

## 12-08 Unaligned `[u8; 24]` Passed as `VARIANT*` (Alignment UB), Unreleased `VARIANT` Leak, and Null-Pointer Deref in `xll.rs` COM Glue

Review: high, [line 67](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L67). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The cells have the alignment of a `VARIANT`, are cleared on every way out, and a null pointer is checked.

## 12-09 Null-Pointer Dereference UB in `raw_len` for 0-Dimensional `SAFEARRAY` in `declare.rs`

Review: high, [line 75](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L75). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An array without dimensions or data has no elements.

## 12-10 Unchecked Out-of-Bounds Slice Indexing Panic in `JitImageSession::invoke_descriptor`

Review: high, [line 87](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L87). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An object of another session is refused.

## 12-11 `TextStream::WriteBlankLines` Unchecked OOM DoS (`[13, 10].repeat(i32::MAX)`)

Review: medium, [line 96](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L96). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Blank lines are written in parts.

## 12-12 Unbounded `GoSub` Stack Growth in VM3 (`CalcTerminator::GoSub` Bypasses `guard_call_depth` / Error 28)

Review: medium, [line 101](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L101). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

After 1,048,576 `GoSub`s that wait for their `Return`, VBA's error 28 comes, in the VM and in compiled code. VBA's own number depends on its stack: 15,334 in a small macro (Excel 16.0.20729). Ours is higher on purpose, so that no macro which works in Excel stops here.

Test: `gosubs_that_never_return_raise_out_of_stack_space`.

## 12-13 `Vm3::do_return` Return-Slot Write Fault Bypasses Caller's `On Error` Handler

Review: medium, [line 106](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L106). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An error while the value is stored is raised in the caller, whose `On Error` handles it.

## 12-14 Integer Overflow & Underflow Hazards in `calcvba-excel/src/xloper.rs` (`CVErr` Subtraction & `XLTYPE_MULTI` Multiplication)

Review: medium, [line 111](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L111). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The subtraction and the product are checked.

## 12-15 Null-Pointer Write UB in `win32_declare.rs` `QueryPerformanceCounter` / `QueryPerformanceFrequency` Shims

Review: medium, [line 118](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L118). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A null pointer gives 0, as Windows does.

## 12-16 `PolicyHost::authorize_host_operation` Fails Open Without `enter_policy()` & `PolicyHost::com()` Direct Forwarding Footgun

Review: low, [line 127](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L127). **True; left as it is, with the reason.**

The two rules hold for every host we have: each call goes in through `enter_policy`, and only the built-in objects ask for `com()`. Both are written down where they are defined.

## 12-17 Ignored `VariantClear` Failure in `abi.rs::store_variant` & Missing `RPC_E_WRONG_THREAD` Distinction in `calcvba_last_error`/`calcvba_close`

Review: low, [line 132](../2026-12-25-baseline-review/pass2/p2-12-calcvba-hal-engine-vm3.md#L132). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

If the target can't be cleared, the call fails and the target stays as it was. The missing distinction between two errors stays: the header says that a session belongs to one thread.
