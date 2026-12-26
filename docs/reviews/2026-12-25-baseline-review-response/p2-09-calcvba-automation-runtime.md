# Answers to p2-09-calcvba-automation-runtime

The review's report: [p2-09-calcvba-automation-runtime.md](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md). The numbers count its findings from the top.

## 09-01 Foreign-Thread Final `Release` After Owner Expiry Drops `!Send` `Rc`/`Weak` and STA COM State Off-Thread (`SafeArray: Send/Sync` Soundness Refutation)

Review: critical, [line 15](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L15). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

When the owner is gone, a last release on another thread keeps the object for good. That costs its memory; its counters and COM references belong to the first thread and are not touched. While the owner lives, the release goes to the owner's thread as before.

## 09-02 Missing `catch_unwind` Across ~40 `extern "system"` COM VTable Entry Points

Review: critical, [line 32](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L32). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A panic that reaches one of these functions ends the program in a defined way since Rust 1.81. The reachable causes that the review names are repaired with 09-03 to 09-15.

## 09-03 `AutomationRecord::read` and `AutomationRecordArray::read` Raw-Copy Borrowed `Object` / `DynamicArray` Pointers Into New `VbaRecord`, Causing Double-Free / UAF

Review: critical, [line 50](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L50). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The projection of a record now has a reference and a copy of its own for every object and array, and releases them. What is read back is a new reference or copy. A dynamic array of records inside a record is refused, because its description is not translated yet.

## 09-04 `libffi` Return-Value ABI Violation & Unguarded `extern "C"` Entry in Linux `AddressOf` Callback Thunks

Review: critical, [line 69](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L69). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The result is written as a whole register with the right sign, as `libffi` asks. A call that comes while the thread ends does nothing.

## 09-05 Null-Pointer Dereference / UB in `SafeArray::resize_last_dimension` and `SafeArray::joined_text` on Shape-Only (`pv_data == null`) Arrays

Review: critical, [line 88](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L88). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Both functions ask first whether the array has data.

## 09-06 Stacked/Tree Borrows Aliasing UB in `VbaRecord::checked_field_by_index` (`self.data.as_slice()` Invalidating `self.start`) and `Variant::as_variant_cell_ptr(&self) -> *mut c_void`

Review: critical, [line 102](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L102). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The size of the record's buffer is known without a borrow of it, and a cell gives a pointer to write through only when it is borrowed for writing.

## 09-07 Unchecked `TASK_HEADER + size` Integer Overflow in `oleaut::co_task_mem_alloc` Causing Zero-Size `alloc` UB / Heap Buffer Overflow

Review: high, [line 122](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L122). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The sum is checked. A size that does not fit gives a null pointer.

## 09-08 `adoptable_vt` Accepts `VT_ARRAY | VT_ERROR` (`0x200A`) While `SafeArrayElementKind` Rejects It — Permanent Leak on Drop and Panic on Clone/Eq/Debug

Review: high, [line 142](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L142). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Arrays of error values are now a kind of element like the others: they are read, copied, compared and freed.

## 09-09 Re-Entrant `RefCell::borrow_mut()` Panics and `&mut` Aliasing Across Drop / COM Callbacks in `object_ref.rs`, `connection_point.rs`, and `oleaut.rs`

Review: high, [line 156](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L156). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

What is replaced or removed is taken out first and released when nothing is borrowed any more, in all four places.

## 09-10 TOCTOU Race Between `SafeArray::drop` and `unlock_raw` (Permanent Orphan Leak) and Unchecked `c_locks` Overflow (UAF)

Review: high, [line 174](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L174). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The count of locks changes under the list's own lock, so an owner that lets go at the same moment either sees no lock or is in the list. A count that would overflow ends the program before memory is freed too early.

## 09-11 Automation `VARIANT` Marshalling Bugs in `automation_record.rs`: Fixed-Size Array Leak on Windows, Raw `Box<VbaRecord>` Escape, Panicking `clone()`, and Unvalidated `VariantCopyInd` Outputs

Review: high, [line 188](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L188). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

- An array of a fixed size is freed as Automation asks.
- A record of the runtime becomes an Automation record with a description of its type.
- A type that the runtime does not hold, such as a file time, is refused.

## 09-12 Re-Entrant `&mut` Aliasing UB in `events.rs` & `callback_thunks.rs`, Stale Executor / Signature Reuse in `register_callback_with_signature`, and Non-LIFO Scope UAF

Review: high, [line 204](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L204). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A slot is shared only when the owner, the procedure, what runs it and the signature are all the same. The rest is not a fault in what calls it: registrations end in the order in which they were made, inside one call, and a callback from within a callback enters the program as any nested call does.

## 09-13 `IDispatch::Invoke` `write_back_byref_args` Overwrites Aliased `ByRef` Parameters With Stale Values

Review: high, [line 218](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L218). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Parameters that share a variable get the first one's value.

## 09-14 `fire_connection_point_event_for_owner` Passes Unprojected Runtime `Variant`s to Foreign COM Sinks, Drops Foreign `pVarResult` via `Variant::drop`, and Leaks Sinks on Panic

Review: high, [line 231](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L231). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

Arguments and the result go through the same conversion as every other call to another component, and each sink that is told holds a reference that goes back in every case.

## 09-15 `Variant::referenced_cell_mut` Safe `&`/`&mut` Aliasing via `clone_reference` and Unbounded `VT_BYREF | VT_VARIANT` Recursion

Review: medium, [line 246](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L246). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A chain of references is followed at most 32 steps, so one that runs in a circle ends. Making a second reference to a cell now needs a promise from the caller (`unsafe`).

## 09-16 Windows x64 `AddressOf` Callback Thunk Hardcodes `a1: u32`, Corrupting Negative Signed `Long` Second Arguments

Review: medium, [line 258](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L258). **Repaired.** [CalcVBA 49047a072](https://github.com/DnaCalc/CalcVBA/commit/49047a072426b104409b833770d6d3cb35210d29).

A negative `Long` arrived correctly, because the value was cut to 32 bits again. But the finding led to a worse case: a second parameter of type `LongPtr`, as in the callback of `EnumWindows`, lost its upper half. All four registers are now passed whole, and the VBA type says how much is meant. Compiled for Windows here; not run there yet.

## 09-17 `FuncDesc::o_vft` (`i16`) and `TypeAttr::cb_size_vft` (`u16`) Silent Integer Truncation on Large Classes (`>= 4096` Slots)

Review: medium, [line 268](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L268). **True in part; that part is repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

A class with more than 4,096 places is past what the runtime makes entry points for, and it is refused there. The numbers can't overflow before that.

## 09-18 `alloc_raw_bstr_filled` Leaks Allocated BSTR Buffer and `live_counters` Entry if `fill` Panics

Review: low, [line 280](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L280). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The new text is freed if filling it panics.

## 09-19 `q.parked` (`BTreeMap<i32, SendCompatPtr>`) Leaks Overwritten `CompatObjectBase` on `compat_identity` Collision Across Bundles

Review: low, [line 290](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L290). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

If two objects should ever share a number, the first is freed and not lost. Executors number their objects without repeats.

## 09-20 Non-Windows `sys_alloc_string_byte_len` Double-Allocates Temporary `Vec<u8>` & `Variant::byref_value` Drops `VT_UNKNOWN` Tag on Null

Review: low, [line 301](../2026-12-25-baseline-review/pass2/p2-09-calcvba-automation-runtime.md#L301). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd).

The text is made in one piece, and a null `IUnknown` keeps its type.
