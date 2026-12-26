# Answers to p2-11-calcvba-com-aot

The review's report: [p2-11-calcvba-com-aot.md](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md). The numbers count its findings from the top.

## 11-01 `!Send` `Rc<dyn Fn>` Dropped on Foreign COM Thread + Double-Free on Refcount Underflow in Event Sink

Review: critical, [line 27](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L27). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

If the last reference to a sink goes on another thread, the sink's memory is kept: its callback belongs to the thread that made it. The callback may remove its own subscription while it runs. A count can't go below zero any more.

## 11-02 Unsound `unsafe impl Sync` and Residual Foreign-Thread Drop UB in `ComEventCallbackValue` (`W1-com-007`)

Review: critical, [line 48](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L48). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The value now stays on the thread that owns it, and what leaves the state is released after the lock is let go. `Sync` is no longer claimed for it.

## 11-03 Use-After-Free of Temporary `ObjectRef` in `put_typed_safe_array_element` (`VT_UNKNOWN`)

Review: critical, [line 60](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L60). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The queried reference lives until the array has a reference of its own.

## 11-04 Misaligned `*mut VARIANT` and `[out, retval]` Pointers Passed to `DispCallFunc`

Review: critical, [line 82](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L82). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The result and the arguments are kept in a type with the alignment of Automation's `VARIANT`.

## 11-05 Type Confusion UB, Missing Thread Check, Uncaught Panic & Broken Named-Arg Mapping in `automation/events.rs`

Review: critical, [line 96](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L96). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A type that VBA does not have, or a record, is refused before the cell is read as one of ours, and a call from another thread gets `RPC_E_WRONG_THREAD`. The order of named arguments is not a fault: events are raised with positions only.

## 11-06 `ComExe` Drops `classes` Before `CoUninitialize()` (Shutdown/Error UAF) & Arbitrary Pointer Free via `WM_APP + 27`

Review: critical, [line 110](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L110). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The classes stay for the whole process, because a client may still hold one. The message that wakes the owning thread carries nothing now; what is to be ended is in a list that only the process itself can reach.

## 11-07 Raw `VT_UNKNOWN` Stored as `native_dispatch` Without `QI(IID_IDispatch)` Causes OOB Vtable Jump

Review: critical, [line 128](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L128). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An `IUnknown` is asked for `IDispatch`. One that does not answer stays what it is: it can be compared and passed on, and a call of a member by name is refused.

## 11-08 `load_library` Caches `GetModuleHandleW` Without Incrementing Module Refcount (DLL Unload UAF)

Review: high, [line 139](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L139). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The cache keeps a reference of its own to the library.

## 11-09 Safe `pub fn invoke_stdcall` Executes Arbitrary Addresses; Non-Windows `i64` Fn-Ptr Dispatch Corrupts 32-Bit/Narrow-Return ABIs

Review: high, [line 148](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L148). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

All of these functions are `unsafe` now, with what the caller promises. The second route is used only outside Windows by tests that call functions of the C library with 64-bit arguments, so it stays.

## 11-10 Nine Safe `pub fn`s Dereference Arbitrary Raw `*mut c_void` + Null `lprgelemdescparam` Dereference in `windows_typelib_loader.rs`

Review: high, [line 161](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L161). **True; left as it is, with the reason.**

These functions are used by the compiler's own build tools and tests, and always with a type library that was just loaded. Marking nine functions and their callers `unsafe` would check nothing.

## 11-11 Missing `catch_unwind` Across All `extern "system"` Exports in `calcvba-comhost` (10 Fns) and `native-template/server.rs` (12 Fns), Plus UTF-8 Slice Panic & Null-`this` Deref

Review: high, [line 181](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L181). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

As 09-02, a panic ends the program in a defined way. The two causes named are repaired: a name is no longer cut in the middle of a character, and the exports check what they are given.

## 11-12 Unvalidated `prog_id` Passed to `RegDeleteTreeW(HKCU, ...)` Can Wipe Entire `HKCU\Software\Classes` Hive

Review: high, [line 194](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L194). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A class name must be `Project.Class`, made of letters, digits, `_`, `-` and inner dots, before it goes into any registry path. An empty name or one with a backslash is refused, on registration too.

## 11-13 Unchecked Refcount Underflows in `LockServer(FALSE)` / `Release()` Enable Premature DLL Unload UAF + Multi-STA `SESSION` Split

Review: high, [line 207](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L207). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

An unlock without its lock does not count. An object that a client releases during a run is ended when the run is over, on the thread that owns it.

## 11-14 Legacy Event Sinks Lack `catch_unwind` and Leak `IDispatch` References on Argument Conversion Error

Review: high, [line 222](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L222). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

References are given back also when an argument can't be converted. A panic ends the program in a defined way (09-02).

## 11-15 Typed ByRef Variable Passed to `[in, out] VARIANT*` Silently Drops Writebacks and Skips `adopt` Validation

Review: high, [line 234](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L234). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

After the call, a value that the other component put in place of the reference is taken over and freed, and no memory of the callee is lost. The variable itself keeps its value, as it does in Excel (measured, 16.0.20729): only what is written through the reference changes it.

## 11-16 COM `ITypeLib` Leaks on `?` and `BSTR` Leaks on Null Function Name in `windows_typelib_loader.rs`

Review: medium, [line 255](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L255). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Both are released on every way out.

## 11-17 COM `SAFEARRAY` Leaks in `windows_vtable.rs` and `ITypeInfo` Leak in `native-template/server.rs`

Review: medium, [line 266](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L266). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

All three: the arrays and the type information are released on every way out.

## 11-18 Unconditional `Box<TYPEDESC>` Leaks, Non-ByRef `SAFEARRAY` Double-Indirection, Null `ComPtr`, and UTF-8 Panic in `oleaut_typelib.rs`

Review: medium, [line 277](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L277). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A call that says it succeeded but gives no interface is now an error. The other parts stay: the memory is a few bytes for each parameter in a compiler that ends after its work, and its inputs are our own descriptions.

## 11-19 Unsynchronized `static mut MODULE_HANDLE` in `calcvba-comhost`

Review: medium, [line 289](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L289). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The handle is an atomic value.

## 11-20 Integer Overflow/Truncation, Unchecked PE Section Name Length, and `.eh_frame_hdr` Alignment Mismatch in `calcvba-pe`

Review: medium, [line 298](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L298). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Lengths and section names are checked. The alignment of the unwind table is as the loader reads it: it has no demand past four bytes.

## 11-21 Dangling Non-Null `DISPPARAMS` Pointers on Empty Calls & Incomplete 16-Byte Cell Comparison in `late_dispatch.rs`

Review: medium, [line 321](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L321). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Empty lists are given as null. A text or array at the same address counts as new after the call, because the callee can have freed the old one.

## 11-22 Unchecked Null `metadata` Passed to `slice::from_raw_parts` & Missing `catch_unwind` in `cvb_com_can_unload`

Review: medium, [line 333](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L333). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A null pointer gives an error before a slice is made.

## 11-23 Unchecked Narrowing Casts (`as u32`) and 32-Bit `usize` Offset Arithmetic in `calcvba-pe` & `calcvba-aot`

Review: low, [line 345](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L345). **True; left as it is, with the reason.**

A compiled program would need more than 4 GB of code or more than 300 million exports. The compiler stops for lack of memory long before.

## 11-24 OOM `assert!` Panic in `windows_variant::alloc_bstr`

Review: low, [line 355](../2026-12-25-baseline-review/pass2/p2-11-calcvba-com-aot.md#L355). **True; left as it is, with the reason.**

Rust itself ends the program when memory runs out, at every one of its own allocations. One more place with an error would not change what happens.
