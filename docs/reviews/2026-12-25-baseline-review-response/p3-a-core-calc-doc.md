# Answers to p3-a-core-calc-doc

The review's report: [p3-a-core-calc-doc.md](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md). The numbers count its findings from the top.

## A-01 Uncapped Range & Cross-Product Materialization in `MAP`/`REDUCE`/`SCAN`/`PIVOTBY` Causes 550 GB OOM and 32-Bit `wasm32` Panic

Review: critical, [line 27](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L27). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

`MAP`, `REDUCE`, `SCAN`, `GROUPBY` and `PIVOTBY` check the number of cells in 64 bits before they read or make any. A range over the whole sheet is refused.

Test: `formulas_over_the_whole_sheet_answer_or_refuse`.

## A-02 VBA-Reachable Stale `CustomXMLNode` Out-of-Bounds Panic, Stack Overflow, and Duplicate-`xmlns` Workbook Corruption (`calc-host` ↔ `calc-xml`)

Review: high, [line 57](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L57). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A node that is gone after an undo is refused. What a macro puts in is held to the depth that can be read, and a prefix is not declared twice.

## A-03 Iterative Calculation Convergence Silently Swallows `excel_overflow_number()` `NaN` Deltas via `f64::max`

Review: high, [line 73](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L73). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Excel's number past the largest double counts as changed until it is the same twice.

## A-04 `GEOMEAN`'s `+Inf` Breaks `calc-func` ↔ `calc-fml` ↔ `calc-engine` Contract (Typed `NotModeled` Refusal on Publish & Unqualified `f64::INFINITY` Leak Inside Expressions)

Review: high, [line 104](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L104). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

See 01-12.

## A-05 Uncapped `REGEXREPLACE` Output (`> 32,767` UTF-16 Units) Published Into `calc-engine` Cells Enables Cross-Cell Exponential OOM and Silent Cache Drop on Save

Review: high, [line 125](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L125). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe).

Excel gives texts longer than 32,767 characters, shows them and saves them whole, so they stay. Its own end is 65,535 characters (see 01-02).

## A-06 C-Library FFI Entry Boundary (`calc-ffi-functions`) Invokes x87 Inline Assembly Without Masking or Clearing Host x87 `FPSW` Exceptions

Review: medium, [line 142](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L142). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Each call into the C libraries starts with the floating-point state of an ordinary program and gives the caller's own state back.

Test: `a_program_that_stops_at_a_lost_bit_can_call_and_keeps_its_state`.

## A-07 Unvalidated Public `WorkbookOp::SetTextSources` / `CellEdit::TextSources` Triggers Panic in `calc-doc::save::sheet`

Review: medium, [line 157](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L157). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A record from outside that is no cell leaves the plain text to be written.

## A-08 Non-Atomic Direct Disk Writes in `dna-onecalc-desktop` and Orphaned Temp File on Write Error in `dna-calc-desktop`

Review: medium, [line 179](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L179). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Both programs save through one function now (see 07-18).

## A-09 `c_api_macros::marked` Bit-Packs Workbook Mark Into Upper 20 Bits of `SheetId::generation()`, Colliding After 4,096 Sheet Generations

Review: low, [line 195](../2026-12-25-baseline-review/pass3/p3-a-core-calc-doc.md#L195). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Past 4,096 deleted sheets the function refuses. It never names another sheet.
