# Answers to p3-e-apps-skin-webview

The review's report: [p3-e-apps-skin-webview.md](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md). The numbers count its findings from the top.

## E-01 `dnacalc --sandbox` Exposes `$HOME`, Workbook/`--dialog-answers` Parent Directories, Non-`C:` `/` Mounts & `W+X` `drive_c` to Landlock

Review: high, [line 14](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L14). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A confined run gets neither the home folder nor the whole computer, whatever its level. If the workbook's folder, or that of a chosen file, holds the home folder, the run is refused and says what to do. Two parts stay:
- Folders that the person names in `mounts.toml` are their own choice.
- The right to execute in a writable folder adds nothing for code that already runs in the process.

Test: `a_confined_run_never_gets_the_home_folder`.

## E-02 `dnacalc serve` Global Unscoped `Policy::forms` Channel, Cross-Tab Form Hijacking/Misrouting & Owner-Thread Modal Deadlock Blocking All Tabs and Agents

Review: high, [line 31](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L31). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

Every message of a form carries the number of its connection, so a form hears only the page that shows it. The answers go to that page. An agent that asks while a macro or form holds the workbook waits at most five minutes and then gets an error, and other requests end when their agent has gone. At most 4,096 inputs wait, and they go when the page leaves.

## E-03 60-Byte WebSocket / Bridge CPU Hang & Multi-GiB OOM DoS in `PageLetters::tell` / `LetterWidths::read`

Review: high, [line 51](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L51). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

See D-02.

## E-04 Symlink Traversal & Infinite-Recursion Stack Overflow in Desktop Unpacked Office Add-in Loader

Review: high, [line 73](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L73). **Not a fault.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

`DirEntry::metadata` does not follow links; Rust's own description says so. A link in the folder is skipped, as the comment says. Beside this, the size of the file that a person chooses is now checked before it is read.

## E-05 `FormulaPolicy` & MOTW Bypass on `Workbooks.Add(Template:=...)` and Pre-Clamp `Workbook_Open` Window

Review: high, [line 88](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L88). **True in part; that part is repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A new workbook made from a file gets what that file may do, and what was allowed to one workbook no longer goes to another. The other two parts were repaired on master before we came to them: a workbook has its level before its `Workbook_Open` runs, and each has its own.

Test: `dc_o1yy3__each_open_workbook_keeps_its_own_macro_security`.

## E-06 `SkinHost::form_input_came` Falls Through Busy Guard Into Panicking `.borrow()`, Plus `App::tick_server` Holds `self.skin.borrow()` Across COM/WebView `post_to` Calls

Review: high, [line 105](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L105). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

Input for a form that comes while the workbook is busy waits for the next one, and a window's tick sends its messages after it has let the workbook go. The dialog of an add-in was already kept out on master.

## E-07 `calc-com-host` `ICTPFactory::CreateCTP` Performs Zero ActiveX Filtering and Propagates Positive Win32 Errors as `SUCCEEDED` HRESULTs

Review: medium, [line 129](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L129). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The error is a real `HRESULT` (see 07-20). For the controls, see B-06.

## E-08 `browser_worker.js` Uncaptured JS Intrinsics Allow Guest Prototype Pollution of Host Bridge Framing

Review: medium, [line 144](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L144). **True; left as it is, with the reason.**

A script that changes the browser's own objects changes them in its own worker. It can give wrong answers to its own cells, which it can do without that. The page's side checks what it reads.

## E-09 Confirmed Desktop WebView Extra-Channel `WireSession` Leak Due to `socketCarrier`-Only `bye` Gate

Review: medium, [line 155](../2026-12-25-baseline-review/pass3/p3-e-apps-skin-webview.md#L155). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The page now says goodbye for each further workbook in every window, and one page has at most 64 open.
