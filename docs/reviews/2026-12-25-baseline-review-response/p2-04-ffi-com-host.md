# Answers to p2-04-ffi-com-host

The review's report: [p2-04-ffi-com-host.md](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md). The numbers count its findings from the top.

## 04-01 Unconditional UB: 88-Byte `&Table` Reference Created from 16-Byte C `dna_table` Pointer + Unchecked `rows * columns` Overflow

Review: critical, [line 20](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L20). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The C structure is now a type of its own with the three fields of the header, so a caller's 16 bytes are read as 16 bytes. The library's own table, with the memory it owns, contains one. The product of rows and columns is checked, and so is its size in bytes.

## 04-02 Macro Security Sandbox Escape: `DnaCalc.Application` COM Server Exposes Unchecked `std::fs::read` / `std::fs::write` to `Guarded` VBA Macros

Review: critical, [line 36](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L36). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- A Guarded macro can no longer open, create from or save to a file through this object. The check is made where a workbook's file is read or written, so it holds for each program that uses the same code.
- The object looks up where a file came from. The macros of a file from the internet, the network or an unknown place do not start.

## 04-03 Missing `catch_unwind` Across `extern "system"` / `extern "C"` Exports in C & Wasm FFI Libraries

Review: critical, [line 56](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L56). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Since Rust 1.81 a panic that reaches an `extern "C"` or `extern "system"` function ends the program in a defined way. It is no undefined behaviour, but the program does stop. The routes to a panic that the review names are gone: a length is counted without a panic, and a size that cannot be allocated gives a null pointer.

## 04-04 Missing Null-Pointer & Slice-Length Checks Before Dereference in `calc-hosting-ffi` and `calc-ffi-functions` Exports

Review: critical, [line 76](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L76). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Every export that writes through a pointer asks first whether there is one, and lengths past the largest possible slice are refused with `DNA_BAD_ARGUMENT`.

## 04-05 Re-Entrant Use-After-Free & Missing Thread Check in `dna_engine_free`, Plus Cross-Thread `RefCell` Data Race in `dna_last_error`

Review: critical, [line 97](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L97). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The engine counts the calls that run on it. `dna_engine_free` during a call, or from another thread, does nothing but note the reason; so does closing a workbook that calculates. `dna_last_error` from another thread gives a fixed text and does not touch the engine.

A test in `calc-ffi-functions/tests/text.rs` and one in `calc-hosting-ffi` hold it.

## 04-06 Stacked Borrows Aliasing UB in Windows COM `Wrapper`/`TearOff` Self-Referential Initialization

Review: critical, [line 110](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L110). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The object is given to its raw pointer first, and everything inside it that points back takes that pointer.

## 04-07 Linux SysV BSTR Integer Truncation & Overflow -> Allocator `Layout` Mismatch UB and Uncaught `extern "C"` Panics

Review: critical, [line 136](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L136). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A text whose length in bytes does not fit in 32 bits gets no memory: the answer is null.

## 04-08 Linux SysV `SafeArray` Missing OOM Null Checks, Integer Overflow, Unchecked `data` Pointer & Uncaught `extern "C"` Panics

Review: critical, [line 151](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L151). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Counts and sizes are multiplied with a check. An array whose bounds don't fit, or that has cells but no data, is refused as a type mismatch. Failed allocations are caught.

## 04-09 Missing `catch_unwind` Across Windows COM (`Dll*`, `runtime.rs`, `#[implement]`) and Linux `sysv.rs` COM Entrypoints

Review: critical, [line 171](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L171). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

As 04-03: the program ends in a defined way. The one route to a panic that the review names, in the registration, now gives an error.

## 04-10 COM Refcount Overflow/Underflow (Potential UAF) and Unchecked Null `this` Across Windows & Linux COM Vtables

Review: high, [line 190](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L190). **True; left as it is, with the reason.**

A client that calls `AddRef` four billion times or passes a null `this` breaks COM's own rules, and every COM server written in C++ fails in the same way. The client runs in our process, so it needs no such route to do harm.

## 04-11 Interface Type Confusion in `dispatch::read_abi` (`IUnknown*` Cast to `IDispatch`) and Unchecked Null Return Before `Interface::from_raw`

Review: high, [line 207](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L207). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

An `IUnknown*` is asked for `IDispatch` and no longer taken for one. A foreign object that reports success and gives a null pointer is refused.

## 04-12 Unbounded Recursion (Stack Overflow DoS) in Array & `VT_BYREF` Marshalling

Review: high, [line 230](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L230). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Values that hold other values are followed 16 deep, in the C library and in both COM hosts. A table that holds itself is refused.

## 04-13 Silent Data Corruption (Fabricated Cell Values) via `u32` Multiplication Overflow in `Cells::at`

Review: high, [line 246](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L246). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The position is worked out in 64 bits, so a cell past the given rows is empty.

## 04-14 32-Bit `usize` Overflow in `dna_set` and `dispatch::names`

Review: high, [line 267](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L267). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Both products are worked out in 64 bits or compared by division.

## 04-15 Permanent `Arc<Apartment>` <-> `Box<Wrapper>` Memory Leak Cycle on Cross-Thread `Release` After `Projection::drop`

Review: high, [line 280](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L280). **True; left as it is, with the reason.**

What is lost is one small object for each that a client still holds after the workbook has gone and then releases from another thread. Freeing it there would touch what belongs to the first thread, which is worse.

## 04-16 Portability Contract Violation: `calc-hosting-ffi` and `calc-ffi-functions` Declare `portability = "portable"` Yet Use Ungated `std::fs` and OS-Binding Dependencies

Review: medium, [line 295](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L295). **True; left as it is, with the reason.**

"Portable" in our architecture check means that the crate compiles for the browser, and these two do. The libraries read a file only when the program that calls them asks for one by name.

## 04-17 `ModuleLease` Dropped Before COM `extension` on Early Error in `Office::connect`

Review: medium, [line 314](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L314). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The library's own reference is now the last to go on every way out.

## 04-18 Foreign COM `AddRef` Invoked While Holding `RefCell` Borrow on `Addin::loader`

Review: medium, [line 328](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L328). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The pointer is copied first and the reference is added when nothing of ours is borrowed, in both places.

## 04-19 Resource & `ObjectRef` Lease Leaks on Error Paths and Unchecked BSTR OOM in Linux `sysv.rs`

Review: medium, [line 343](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L343). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

When an array cannot be converted, the elements made so far are cleared and the objects of the others released. A result that nobody takes releases the objects inside its arrays too. A text without memory gives `E_OUTOFMEMORY`.

## 04-20 Partial Mutation on Re-Entrant `dna_define` Failure, Unchecked Non-Finite `Settings::now`, and Silent `ERROR` Truncation

Review: medium, [line 356](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L356). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All workbooks of an engine get the new function, or all keep the functions of before. A time that is no finite number is a bad argument.

## 04-21 Non-`ManuallyDrop` COM Interface Cache in Thread-Local `typeinfo::TYPES`

Review: medium, [line 371](../2026-12-25-baseline-review/pass2/p2-04-ffi-com-host.md#L371). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The cache is never released, as the applications beside it.
