# Answers to p3-b-host-ffi-com-xll

The review's report: [p3-b-host-ffi-com-xll.md](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md). The numbers count its findings from the top.

## B-01 Unconstrained Surrogate-to-Controller Privilege Escalation via `Service` Callbacks (Arbitrary File Read/Write, Macro-Security Downgrade & Path-Traversal Process Launch)

Review: critical, [line 17](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L17). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The add-in process can only read or write a file that the person opened or saved to, can only name a plain file, and can't change the macro level. What it writes for DNA Calc is marked as coming from elsewhere. One limit for all of its requests together stays the size of a message.

## B-02 `dna-onecalc-desktop` Completely Bypasses `MacroSecurity::Off` / `Guarded` & MOTW When Loading `.xlam`, `.xll`, and VBA Modules

Review: critical, [line 36](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L36). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

VBA that the person loads runs at least Guarded and never above their level. An `.xll` is a program, so it asks for a decision when it comes from the internet or the network. A level set for one run holds for all of them.

Test: `a_pinned_level_holds_for_the_add_ins_the_person_loads`.

## B-03 Windows STA Teardown Leak Past `CoUninitialize()` in `dna-calc-desktop` (`--app` & `--engine`) via `HostRuntime::thread_default()` → `HostSession` → `AutomationObserver` → Strong `Rc<Projection>`

Review: critical, [line 53](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L53). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A workbook no longer keeps the COM objects, so they go before COM does.

## B-04 Missing `fnclex` Before Restoring Caller x87 Control Word Causes `#MF` (`SIGFPE` / `STATUS_FLOAT_*`) Crashes Across FFI/COM/XLL Boundaries

Review: high, [line 76](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L76). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

See 01-08, and A-06 for the state of the calling program.

## B-05 Surrogate IPC Resource Exhaustion, `Refusal::Parent` Deadlock, Broken-Pipe Stall & UI Freeze

Review: high, [line 96](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L96). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- The pipe holds a fixed amount.
- A refused question is answered, so the add-in process does not wait for ever.
- Its last bytes are taken before a closed pipe counts as closed.
- The person can stop a process that never stops talking.

## B-06 Positive Win32 Error Code Returned as `HRESULT`, Re-entrant `NativePanes::open` `RefCell` Panic, and Unfiltered ActiveX Instantiation

Review: high, [line 115](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L115). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The error is a real `HRESULT`, and windows of panes move when nothing is in use. Any control can still be made: a COM add-in runs with the person's own rights and can make it without us.

## B-07 Cross-Crate `MacroSecurity::Guarded` Bypass Confirmed in `calc-hosting-ffi` (`dna_read_files_with` & `com.rs`) and `dna-calc-desktop --engine`, Plus Failed Privilege Downgrade on `ProgramAutomation` / `WorkbookAutomation`

Review: high, [line 133](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L133). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

See 04-02 and 06-02. All callers go through the one check where files are read and written.

## B-08 COM `IDispatch` Reference Leak in `calc-vba::SpreadsheetHost::bind_native_dispatch_*` When `self.com` Is `None`

Review: medium, [line 157](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L157). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The reference is given back when nobody takes it. CalcVBA now says the same in its contract (see D-03).

## B-09 Poisoning Cascade in `calc-xll-host` (`async_return` → `take_async_returns`), Re-entrant `RefCell` Panics in `calc-hosting-ffi`, and Error-Path Session Adoption Leak in `Factory::create`

Review: medium, [line 173](../2026-12-25-baseline-review/pass3/p3-b-host-ffi-com-xll.md#L173). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Locks are taken over after a panic, a workbook that calculates answers with an error, and a workbook whose macros can't be prepared is not left among the open ones.
