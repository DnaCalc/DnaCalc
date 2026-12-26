# Answers to p2-06-host-vba-js

The review's report: [p2-06-host-vba-js.md](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md). The numbers count its findings from the top.

## 06-01 `MacroSecurity::Guarded` Completely Bypassed on the Excel Object Model for All Non-`.xlam` Workbooks (`.xlsm`/`.xlsb`/`.xltm`)

Review: critical, [line 19](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L19). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A workbook's own macros had no Excel object model that checked members, that is true. What the level bars was checked one step later, where a macro reaches files, programs and COM, so `Workbooks.Open`, `SaveAs`, `Shell` and `SendKeys` were refused at Guarded in the program. Embedders that gave their own file loader had a gap there. It is closed at the same place, for reading and writing (see 04-02 and 06-02).

## 06-02 Guarded Sandbox Escape via Missing `reach.json` File I/O Declarations & `Factory::read` Policy-Refusal Fallback

Review: critical, [line 40](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L40). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Before a workbook is read or written for a macro, the level of the macro that runs is asked, also when the host has a loader of its own. That one check covers `Workbooks.Add` with a template and every other member that comes to the same code, whatever the list of members says.

## 06-03 Use-After-Free of `Box<HeapWatch>` on `V8::load_module` Error Path

Review: critical, [line 67](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L67). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

What V8's callback points at now goes after V8's instance, also when the script does not load.

## 06-04 `extern "C"` Unwind UB & Concurrent Atomic Wrap-Around in V8 `Budget` Allocator

Review: critical, [line 84](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L84). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Memory is counted in one step that never goes past the limit, not even for a moment. Freeing no longer has a route to a panic.

## 06-05 Multi-User Temp-Dir Symlink / Pre-Creation Hijack & Non-CSPRNG Auth Token in DAP Rendezvous

Review: critical, [line 104](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L104). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd), [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The file is in `$XDG_RUNTIME_DIR/calcvba-debug`, else in a folder with the user's number in its name. The folder must be the user's own and closed to others, and the file is made new and never through a link. The token stays as it was: it is made from the random keys that the operating system gives each process.

Test: `a_rendezvous_folder_that_others_can_open_is_refused`.

## 06-06 MOTW & `ProjectGrant` Bypass on Workbooks Opened by VBA (`Workbooks.Open` / `Workbooks.Add(Template:=...)`)

Review: high, [line 123](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L123). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

In the desktop app each workbook already had its own level when a macro opened it, whatever file it came from. Two gaps were left, and both are closed:
- A program that uses the COM object or the library now looks up where the file came from.
- A new workbook made from a file (`Workbooks.Add` with a template) gets what that file may do.

Test: `dc_o1yy3__each_open_workbook_keeps_its_own_macro_security`, which now also makes a workbook from a download.

## 06-07 Guaranteed Out-of-Bounds Slice Panics, `wasm32` `usize` Overflow & 2 GiB OOM DoS in `VirtualFileSystem`

Review: high, [line 135](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L135). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Reading past the end gives nothing, positions are added with a check, and one file holds at most 256 MB.

Test: `a_far_position_and_a_failed_rename_lose_nothing`.

## 06-08 Destructive Data Loss on Failed Rename in `VirtualFileSystem::name_variant`

Review: high, [line 154](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L154). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The new place is checked before the old one is given up.

Test: `a_far_position_and_a_failed_rename_lose_nothing`.

## 06-09 Unbounded V8 Heap-Ceiling Ratcheting via `near_heap_limit`

Review: high, [line 165](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L165). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

After a call that filled the heap, the limit goes back to where it was. If the script keeps what filled the heap, its next calls are refused.

## 06-10 Per-Invocation OS Thread Spawn DoS & Panic on Thread Exhaustion in V8 `Watchdog`

Review: high, [line 176](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L176). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

When the system gives no thread, the call ends with an error. One thread for each call stays: V8 is not in a product we ship, and the call must be ended from outside.

## 06-11 `QuickJs` `LATER` Prototype Pollution (Request-ID Spoofing), Persistent Runaway Timers & Missing Stack Limit

Review: high, [line 189](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L189). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- A script that ran too long loses its timers and all it still owed, so it can't stop the program again and again.
- A result for a request that is not open is dropped. A script that changes the built-in objects can only give wrong answers to its own cells, which it can do without that.
- QuickJS has a limit for its stack already (256 KB, its default).

## 06-12 Unbounded Memory & O(N²) Handle-Allocation DoS + `i32` Overflow in `calc-office-js`

Review: high, [line 202](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L202). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

An add-in holds at most 1,000,000 objects. The last 4,096 batch numbers are remembered, and an older number counts as answered. A new handle continues where the last one ended, and offsets stop at the ends of the integers.

## 06-13 Unvalidated URL Schemes & Unbounded DOM Complexity in `calc-office-js` Manifest Loader

Review: medium, [line 228](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L228). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A manifest has at most 1 MB. Its page and scripts must be `https` or `http` addresses or files beside it. `http` stays, because add-ins under development use it.

Test: `a_page_is_a_web_address_or_a_file_beside_the_manifest`.

## 06-14 `DNACFS01` Binary Store Unbounded Recursion Stack Overflow & Silent `u32` Truncation

Review: medium, [line 240](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L240). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Folders go 128 deep, and one file has at most 256 MB, so no length goes past 32 bits.

## 06-15 Symlink Escape Out of Mounted / Confined Directories in `macro_files::host_file`

Review: medium, [line 252](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L252). **True in part; that part is repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A link inside a folder is followed, because people keep links in their folders and mean them. On Linux `--sandbox` confines the process with the kernel, which checks where a link leads, so a link does not get out. The last group tightened what such a run is given: never the home folder or the whole computer.

Test: `a_confined_run_never_gets_the_home_folder`.

## 06-16 Unchecked `SharedArrayBuffer` Length Overflow, Unbounded Inbox & Depth Leak in `BrowserWorker` / `BrowserGuest`

Review: medium, [line 263](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L263). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The length from shared memory is checked against the buffer. The inbox has no limit, because the page and the worker are both the person's own browser tab and the add-in can fill its own memory anyway. The count of nested calls is only wrong after a panic, and a panic ends the worker.

## 06-17 Missing Panic-Safe `Drop` Guards on Thread-Local State Across `calc-vba`, `calc-host`, and `calc-object-model`

Review: medium, [line 277](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L277). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

`with_opener_events` and `call_as_application` put their state back when they are left in any way. `RUN_DEPTH` already did.

## 06-18 Unbounded `Box::leak` String Interning in `calc-host-vba`

Review: medium, [line 293](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L293). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

At most 1,024 names are kept. They are the names of our own open work, so there are few.

## 06-19 `Executor::release` and `Executor::bind` Hold `handles.borrow_mut()` Across `ObjectModel::released`

Review: low, [line 304](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L304). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Objects are released after the table is let go.

## 06-20 Audit Verification Notes: `CallStack` Soundness, `calcforms.rs` TLS Counters & `tables.rs` / `copy_metadata.rs` / `actions.rs` Panic Audit

Review: low, [line 315](../2026-12-25-baseline-review/pass2/p2-06-host-vba-js.md#L315). **True; left as it is, with the reason.**

This is the review's note that it found no fault here. The two hardenings it suggests need two billion windows in one session, or a state that it says cannot come about.
