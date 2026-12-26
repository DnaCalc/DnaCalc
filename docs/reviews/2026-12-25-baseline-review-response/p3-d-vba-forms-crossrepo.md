# Answers to p3-d-vba-forms-crossrepo

The review's report: [p3-d-vba-forms-crossrepo.md](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md). The numbers count its findings from the top.

## D-01 Untrusted ActiveX/Chart `<xdr:row>` / `<xdr:col>` 4.29-Billion-Iteration CPU DoS & Negative-Size Flow Across `calc-doc` → `calc-host` → `calc-host-vba` → `CalcForms`

Review: high, [line 15](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L15). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

Places are counted from the bands that the sheet lists and not row by row, corners past the sheet count as its edge, and sizes are never below 0.

## D-02 29-Billion-Iteration CPU & Memory DoS via Unbounded `LetterWidths::read` Ranges Across `dnacalc serve` / `MessageLink` → `calc-form-drawing`

Review: high, [line 45](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L45). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

At most 65,536 letters and 256 tables and faces are read.

Test: `text_is_measured_with_the_letters_of_its_face_and_style`.

## D-03 Cross-Repo COM Refcount Ownership Split on `bind_native_dispatch_*` Error Paths

Review: high, [line 65](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L65). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd), [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Both sides now say and do the same: the reference goes over with the call, also when it fails.

## D-04 Cross-Repo Compiled Image ABI (`library.image` / `extra.image` / `forms.image`) Lacks Schema Digest, Revision Check & Declaration Parity, Plus Directory-Only `build.rs` Staleness

Review: high, [line 90](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L90). **True in part; that part is repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

All images are made in one build with one CalcVBA, and the check of the lock file (see 16-12) now makes sure of that. An image that comes from bytes was already checked in full when it is loaded. A changed source does run the build again (see 15-11).

## D-05 Cross-Repo VBA Code Injection Chain Across `calcvba-office` → `calc-host-vba` → `calc-vba` → `CalcForms`

Review: high, [line 113](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L113). **True in part; that part is repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1), [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

See 15-02. A form's controls whose names are no VBA names are left out before the class is made, and the class checks them again.

## D-06 VBA Debugger Break-Mode Re-Entrancy, Modal Dialog Stacking, Permanent Listener Death & UI-Thread Hang on Drop Across `dna-calc-desktop` ↔ `calc-vba-debug` ↔ `calcvba-debug-agent`

Review: high, [line 135](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L135). **Repaired.** [CalcVBA 34b077317](https://github.com/DnaCalc/CalcVBA/commit/34b07731722793e0ac34038f291e100d66f1e8fd), [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

The agent goes also when the window closes during a stop, the listener outlives a bad connection, and closing it ends a handshake at once. While a macro is stopped, a second dialog is refused.

## D-07 Uncaught VBA Execution in `Board::drop` Inside Win32 `WM_NCDESTROY`, Multi-Pane Shaper Clobber & Unbounded `Letters` Font Duplication

Review: medium, [line 165](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L165). **Repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

A form's own code no longer runs while its window is taken down after a failure, each pane keeps its own letters, and a font file is loaded once.

## D-08 Cross-Workbook `SURFACE`/`DRAWN`/`PICTURES`/`FACES` Sharing & `dnacalc serve` Non-Parkable Modal-Form Blocking of HTTP Agent Threads

Review: medium, [line 187](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L187). **True in part; that part is repaired.** [DnaCalc 7e7fe17b9](https://github.com/DnaCalc/DnaCalc/commit/7e7fe17b92b5b2009e75cb612a3ed336d9dc67b1).

Forms of several workbooks share the one place where forms are drawn, and that is safe: each has its own numbers. A served page now gets only its own forms (see E-02), and an agent that asks while a dialog is open gets an error after five minutes at most.

## D-09 `calcforms-pal-web::CanvasShaper` `Send + Sync` Auto-Trait vs `thread_local! RefCell` Runtime Panic & Clobber (Soundness Clarification)

Review: low, [line 208](../2026-12-25-baseline-review/pass3/p3-d-vba-forms-crossrepo.md#L208). **True in part; that part is repaired.** [CalcForms 777ff27ea](https://github.com/DnaCalc/CalcForms/commit/777ff27ea58dc056d942923880f48fdf330bd04e).

As the review says, this is no fault of memory. Measuring without a canvas no longer stops the page (see 15-07).
