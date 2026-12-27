# Answers to p2-05-xll-addin-surrogate

The review's report: [p2-05-xll-addin-surrogate.md](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md). The numbers count its findings from the top.

## 05-01 Unwind Across `extern "C"` & Unbounded Queue in `post_macro12`

Review: critical, [line 30](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L30). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

At most 65,536 posted macros wait. The queue is copied before anything is asked about its entries, and a lock that a panic left behind is taken over. As 04-03 says, a panic that reaches C ends the program in a defined way.

## 05-02 C-ABI RTD `collect` Callback Missing `catch_unwind`, Unchecked Null `context` Deref, and Unaligned Slice UB

Review: critical, [line 39](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L39). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A null place for the answer is refused, values are read without asking the server to align them, and the sizes are held to limits: 2^24 characters for a text and 2^22 values for one refresh.

## 05-03 Heap Buffer Overflow & Over-Read on `XllType::InPlace(n)` with Non-In-Place String Arguments (`C`, `D`, `C%`, `D%`)

Review: critical, [line 51](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L51). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

An argument in which the procedure writes its answer always gets the whole buffer that the "in place" types get, whatever its type letter says. An array that comes back larger than the one that was given is refused. The same holds for worksheet functions in `invoke.rs`.

## 05-04 Panic-in-`Drop` Process Aborts in `Pending::drop`, `XllHost::drop`, and `AsyncCall::drop`

Review: high, [line 62](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L62). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All three take over a lock that a panic left behind, and ask whether the state is free. If it is not, the entry stays, revoked.

## 05-05 Eager Unbounded LZMA & Resource Decompression Bomb in `windows_addin.rs`

Review: high, [line 73](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L73). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The limit of 512 MB now holds for all parts of an add-in together, there are at most 65,536 parts, and a part that we only count is not unpacked.

## 05-06 64-bit Non-Cryptographic `DefaultHasher` Cache Key Collision, Same-PID Temp File Race, and Symlink/TOCTOU Risk

Review: high, [line 81](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L81). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The folder's name is a SHA-256 of the file's path and content. The new file has a name of its own for each attempt, is made new and never through a link, and the folder is closed to other users.

## 05-07 Newline Injection in `comaddin.txt` & Unescaped `.NET` Module Name XML Injection in `.dna`

Review: high, [line 92](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L92). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A folder or part whose name has a control character is refused, and every name that goes into the `.dna` file is written as an attribute value. A part of the add-in can no longer take the place of our own helper either.

## 05-08 `calc-surrogate-wire`: Silent `u32::MAX` Length Clamping Stream Desync, Unbounded `Decoder::push`, and 32-bit `HEADER_LEN + length` Overflow

Review: high, [line 101](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L101). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The limit of one message is held where header and message are added, so the sum can't overflow. The other two parts can't come about: no message reaches 4 GB, because both sides hold it to the limit first, and the reader is given only what one read of the pipe brings.

## 05-09 Unbounded Recursion (Stack Overflow) & Unvalidated Pre-Allocation / Non-Finite `f64` Escape in `calc-xll-page/src/wire.rs`

Review: high, [line 114](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L114). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

An array inside an array is refused before it is read, the number of values can't be more than the bytes that are left, and a number that is not finite becomes `#NUM!`.

## 05-10 Re-entrant `RefCell` Panic in `RtdClient::has_live_servers` and Read Accessors During Native RTD Server Callbacks

Review: medium, [line 129](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L129). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Every question that can come while a server is at work now asks whether the state is free. While it is not, the server counts as live.

## 05-11 `Pool::drop` Unconditional `thread.join()` Hang & Worker Pool Startup/Poison Panics

Review: medium, [line 134](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L134). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A computer that gives no more threads calculates with fewer, and a lock left by a panic is taken over. Waiting for a thread at the end stays: a thread that is still in the add-in's code can't be ended safely, and the host already leaves the pool alone when calls are open.

## 05-12 Non-Finite `f64` Elements in `Fp12` Arrays Bypass Validation in `call.rs` & `normalize_return`

Review: medium, [line 139](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L139). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A number in an array that is not finite is refused, as for worksheet functions.

## 05-13 `calc-xll-page`: 64-bit Async Request ID Truncated to 32-bit `u32` & Unbounded `DataView` Slice in `guest.js`

Review: medium, [line 144](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L144). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The handle has the low 32 bits, and the page keeps the whole number beside it. The length is checked before the first four bytes are read.

## 05-14 `sys/unix.rs`: `dlopen(NULL)` Refcount Leak per `xlGetInstPtr`, Unchecked `dlopen(NULL)` Null Handle, and `pthread_self()` Truncation on Non-Linux Unix

Review: medium, [line 151](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L151). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The program's own handle is asked for once, a null handle is not closed, and a thread has a number of our own.

## 05-15 `rtd.rs`: Leaked Native RTD Server Handle on Partial Export Resolution & Missing `async_issued` on Shared Modules

Review: medium, [line 162](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L162). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All exports are looked up before the server is made. The mark is set on every add-in that shares the library.

## 05-16 `calc-surrogate-wire`: Unbounded `ControllerLink::refused` Set & Duplicate Callback Request ID Coalescing + Permissive `Incarnation::parse`

Review: medium, [line 169](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L169). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A number that is 0 or already in use ends the connection with an error, so neither set grows with repeats. The start number takes only digits.

## 05-17 Latent Calling-Convention Mismatch (`md_callback12` `extern "C"` vs `Callback12` `extern "system"`), Missing `catch_unwind` in OS Enumerators, and 64 KiB Stack Buffer in `Module::drop`

Review: low, [line 180](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L180). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The large buffer is now in ordinary memory. The two calling conventions are one on 64-bit Windows, and the crate builds for nothing else.

## 05-18 Unpacked `.xll` Bundles Entire Parent Directory & `call.rs` Windows `len as i32` / Unbounded `CString` Input

Review: low, [line 189](../2026-12-25-baseline-review/pass2/p2-05-xll-addin-surrogate.md#L189). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The folder's files count towards the 512 MB of an add-in, and a text of a call has at most 32,767 characters. A packed add-in is not affected. Excel-DNA itself takes what stands beside an unpacked one.
