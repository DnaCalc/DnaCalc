# Answers to p2-07-desktop-platform-servers

The review's report: [p2-07-desktop-platform-servers.md](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md). The numbers count its findings from the top.

## 07-01 Windows WebView2 Host Lacks `WebMessageReceived` Origin Enforcement and `NavigationStarting` / `NewWindowRequested` Lockdown

Review: critical, [line 22](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L22). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The Windows view now stays on its page. A link elsewhere opens in the person's browser, and anything that is no web or mail address is dropped. Only messages from the page's own origin are heard, and other origins can't read the page's files. Compiled for Windows here; not tried on a Windows screen yet.

## 07-02 Use-After-Free / Double-Drop of `Rc<Pane>` When `CreateWindowExW` Fails After `WM_NCCREATE`

Review: critical, [line 42](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L42). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

When the window can't be made, the reference is taken back only if the window has not given it back itself.

## 07-03 `dnacalc serve` Unbounded 256 MiB-Stack Thread-Per-Connection DoS and Fatal Accept/Spawn Crash

Review: critical, [line 60](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L60). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

At most 128 connections are served at one time, each on a small stack; one too many is hung up on. A connection that fails, or a computer short of handles, no longer ends the server.

Test: `too_many_connections_are_hung_up_on_and_the_server_goes_on`.

## 07-04 Path Traversal and MOTW Stripping in OneCalc `open_in_dna_calc`, Plus Unscoped Surrogate `Files` Callbacks

Review: critical, [line 73](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L73). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A name from the page or the add-in process must be a plain file name. The copy that opens in DNA Calc is marked as coming from elsewhere, so its macros don't start on their own. The add-in process can only name files that the person opened or saved to.

## 07-05 Linux `--sandbox` Seccomp Filter Leaves Cross-Process Memory, IPC, Keyring & Namespace Syscalls Allowed

Review: high, [line 89](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L89). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The filter now refuses 28 system calls: every route to other processes' memory, message queues and shared memory, the person's keys, new name spaces and more. Text put into the terminal is refused too, and a system call of another architecture ends the process.

Test: `a_filtered_thread_reaches_no_other_process_and_still_starts_threads`.

## 07-06 Unvalidated OS URL/Shell Launchers in `dialogs::open_url` Across All Three Platforms

Review: high, [line 104](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L104). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All three systems open only `http`, `https` and `mailto` addresses. Folders have a function of their own, which opens nothing but a folder.

Test: `only_web_and_mail_addresses_leave_the_program`.

## 07-07 `--debug-port` Disables DevTools Origin Protection via `--remote-allow-origins=*`

Review: high, [line 121](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L121). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Only a page of the debugging port itself may connect.

## 07-08 Pre-Limit Memory Allocation / OOM in Outbound HTTP Transports (`winhttp.rs`, `mac/http.rs`) and Unchecked Redirect SSRF

Review: high, [line 133](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L133). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- On Windows the answer is read up to one byte past the limit. On a Mac the download is stopped when more than the limit has arrived.
- Each redirect was already checked as a new request.
- An address with a name and password, or with control characters, is refused.

## 07-09 Unbounded OS Thread Spawning, Panic-on-EAGAIN, and Lost `WM_BACKGROUND` Wakeups in `Background` / `ThreadedFetch`

Review: high, [line 151](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L151). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

At most 16 threads run these requests and the others wait. A computer that refuses a thread no longer stops the program, and a job that panics stops no other. The program also asks for finished work now and then, because Windows can drop the message that says so.

Test: `a_thousand_jobs_share_a_few_threads_and_one_that_panics_stops_none`.

## 07-10 `RefCell` Re-Entrancy Panics Across Nested STA Message Pumps and COM Callbacks

Review: high, [line 166](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L166). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

Every message of the page asks first whether the workbook is free. If it is not, the message waits and is given again when it is. The windows of native panes, the events of COM add-ins and the input of forms have the same rule.

## 07-11 Windows `origin::is_network_path` Bypass via `\\.\UNC\...`, Mixed-Slash `\\?\UNC/...`, and Forward-Slash Device Paths `//./Z:/...`

Review: high, [line 181](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L181). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

`\\.\UNC\`, either slash in either place, and drives of a network named as devices all count as the network. So does `GLOBALROOT`, which reaches any device.

## 07-12 `LocalFiles` (`IMPORTCSV`/`IMPORTTEXT`) TOCTOU, Symlink Following, Linux `/proc` Pseudo-File Reads, Mapped Network Drives, and Windows `CON:stream` Device Bypass

Review: high, [line 197](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L197). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

What was opened is what is checked, not the name. A name with a device before a colon is refused, and so are drives of the network. On Linux a file that the kernel makes up, such as `/proc/self/environ`, is refused. A link to an ordinary file is followed: the person's own links are meant.

Test: `a_file_the_system_makes_up_is_not_read`.

## 07-13 Win32 `WndProc`s in `shell.rs` Lack `catch_unwind` and Null-Check on `WM_DPICHANGED`; `pump_pending` Drops Thread Messages

Review: medium, [line 213](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L213). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The null pointer and the messages of the thread are repaired. A panic in a window procedure ends the program in a defined way (see 04-03).

## 07-14 Cross-Platform `wry` WebView (`window/webview.rs` & `window/gtk/view.rs`) Security Gaps

Review: medium, [line 226](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L226). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- A `blob:` address is followed only if this page made it.
- A view without an origin of its own hears nothing.
- A download without a usable name is cancelled.
- Only the page itself may read the clipboard.

## 07-15 Non-RAII `HOLDING` / `ASKING` / `replaying` Flags (Including Nesting Clobber) and Unbounded `break_held` / Extra-Channel Maps

Review: medium, [line 245](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L245). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The marks are put back to what they were, also after a panic, and a page has at most 64 more workbooks open. The list of held "break" requests stays without a limit: a person adds to it with a key.

## 07-16 Loopback Slowloris Exhaustion in `read_header` / `answer_post`

Review: medium, [line 259](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L259). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The header and the body each have 10 seconds in all, however slowly the bytes come.

## 07-17 Synchronous CPU & Memory Amplification on `/characters?` Glyph Rasterization

Review: medium, [line 271](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L271). **True; left as it is, with the reason.**

The page that asks is our own, and it asks for each size once. The letters are kept after that.

## 07-18 Predictable Temporary Filename & Symlink-Following Write in `write_replacing`

Review: medium, [line 286](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L286). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The new file has a name that nobody can guess and that no file has yet. If the save fails, the new file goes and the old one stays.

Test: `a_save_replaces_the_file_or_leaves_it_and_nothing_beside_it`.

## 07-19 Unbounded `mpsc::channel()` and Thread-Spawn Panic in `StreamWire`

Review: medium, [line 297](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L297). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

At most 1 GB waits, which is more than the longest message, so two ends that both write can't wait for each other. Without a thread the other end counts as gone.

## 07-20 `task_pane.rs` Missing `atl.dll` Null Check, Ignored `AtlAxWinInit` Failure, and Positive Win32 Error Returned as HRESULT

Review: medium, [line 308](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L308). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

All three: a missing library and a failed start end the pane, and the error is given as an `HRESULT`.

## 07-21 macOS `Shell::drop` Leaves `NSApplication`/`NSWindow` Delegates Set; GTK File Dialogs Leak Toplevel Windows

Review: low, [line 322](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L322). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The dialogs of GTK are destroyed when they close. The Mac part is not a fault: both references are weak, so they are empty after the delegate has gone.

## 07-22 Non-CSPRNG `surrogate::random_bits` and Duplicate `Sec-Fetch-Site` Header Blind Spot in `serve.rs`

Review: low, [line 335](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L335). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The start number of the add-in process now comes from the operating system. A request that repeats the header has already failed by then: it must have the secret of the page, which no other page has.

## 07-23 `calc-form-pane` Self-Referential COM Cycle and Unchecked Pixel/Timer Multiplications

Review: low, [line 348](../2026-12-25-baseline-review/pass2/p2-07-desktop-platform-servers.md#L348). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Sizes and delays stop at the largest number. The reference to itself is the one that OLE asks for while the control is active. A container that never ends the activation breaks OLE's rules.
