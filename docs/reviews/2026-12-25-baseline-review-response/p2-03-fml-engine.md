# Answers to p2-03-fml-engine

The review's report: [p2-03-fml-engine.md](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md). The numbers count its findings from the top.

## 03-01 Unbounded 17-Billion-Cell Spill Check Loop & OOM on Self-Referential Whole-Sheet Formula (`=A:XFD`)

Review: critical, [line 20](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L20). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The search compares the area with the largest range that can be lifted as an array (2^24 cells) before it asks for the first cell. A larger one is refused at once, as reading it would have been.

## 03-02 Unbounded Cell-by-Cell Materialization of Untrusted `DataTable` and `ArrayFormula` Areas (17-Billion-Cell OOM / `IdAllocator` Panic)

Review: critical, [line 38](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L38). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

- The data tables of a workbook hold at most 2^20 cells together. A table past that stays in the file as it was, with its saved values.
- An array formula fills at most 2^24 cells; a larger one is refused.
- What reads such an area is found by its area and not cell by cell.

## 03-03 Parallel Recalculation Nondeterminism & False `NotModeled` Refusals Due to Unpropagated `CALL_DEPTH_LIMIT` TLS and Default Worker Stacks

Review: high, [line 54](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L54). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A formula that stops at a worker's call depth goes to the owner, whose stack may be larger. The answer no longer depends on which thread took the formula.

## 03-04 Unbounded Native Stack Recursion in Data Table What-If Evaluation (`WhatIf::outcome`)

Review: high, [line 74](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L74). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A chain is followed 16 formulas deep. The formula where it stopped is then evaluated first and the ones before it are run again, so a chain of thousands uses little of the stack.

## 03-05 `InvokeExpr` Bypasses `MAX_FUNCTION_NESTING = 64` in Formula Parser

Review: high, [line 90](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L90). **Repaired.** [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe).

A call of a value, as in `(f)((f)(1))`, now counts as a level like a call of a name. Excel takes 64 of them and refuses 65 (measured, 16.0.20729).

Test: `calls_of_a_value_nest_as_deep_as_calls_of_a_name`.

## 03-06 Parallel Recalculation (and Single-Thread Pinning) Strips `CallableTable`/`ReferenceHandles`/`RtdConnector` from Database Functions (`D*`) Whose Criterion Calls a UDF or RTD

Review: high, [line 105](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L105). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A formula with a D function goes to the owner whenever any function is registered, because its criterion may call one.

## 03-07 Signed `i64` Overflow Panic on User Cell Entry Numbers with `i64::MAX`/`i64::MIN` Exponent

Review: medium, [line 122](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L122). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The exponent is added so that it stops at the ends of the integers.

Test: `an_exponent_at_the_end_of_the_integers_is_read`.

## 03-08 Unbounded Native Stack Recursion in `spelled_reference_is_range` on Chained Sheet Qualifiers

Review: medium, [line 142](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L142). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Chained qualifiers are followed by a loop.

## 03-09 RTD Connection Queue Corruption & Permanent Lease Leak on Part/F9/Trace Evaluations in `calc-formula-host`

Review: medium, [line 157](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L157). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

When a part ends, what it connected is taken out of the queue and handed to the owner as unread, so the owner disconnects it. If the formula itself reads the topic next, it keeps the connection.

## 03-10 `publish_ready` Omits `inputs.edition() != work.edition` Check & Leaves Prefix Half-Published Without Failing on Invalid Certificate

Review: medium, [line 174](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L174). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

`publish_ready` now compares the edition as `step` and `finish` do. The second part is not a fault: a valid prefix may stand before one that fails, and the failure still stops the command before a later callback starts.

## 03-11 `CallableTable::register_rtd`, `register_fetch_route`, and `register_import_route` Leak Slots and Leave Replaced Route Handles Live

Review: medium, [line 189](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L189). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A route that is replaced frees its place, so an older plan no longer finds it.

## 03-12 `WhatIfReader` Silently Drops `WorkbookReader`-Local `ReadDenial`s, Downgrading Typed Refusals to `MissingInput`

Review: medium, [line 213](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L213). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

The refusal is noted by the reader that met it and given on, so a failed PivotTable refresh is named as such.

## 03-13 `Session::republish` Silently Drops Entire Local VBA Module on a Single Name Collision

Review: medium, [line 229](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L229). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

Only the name that the owner takes is left out. The other functions of the module stay.

## 03-14 Lock-Poisoning `.expect()`/`.unwrap()` Cascades in Pure Recalc Caches & Counter Inflation in `Lines::admit`

Review: low, [line 244](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L244). **True in part; that part is repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956).

A rejected request no longer counts. The locks stay as they are: a panic in the middle of a recalculation is a fault of ours that should be seen, and the caches it leaves behind cannot be trusted.

## 03-15 Unbounded `SessionRtd::admissions` Queue & Unbounded F9 `formula_literal` Array String Expansion

Review: low, [line 258](../2026-12-25-baseline-review/pass2/p2-03-fml-engine.md#L258). **Repaired.** [DnaCalc 57a770c41](https://github.com/DnaCalc/DnaCalc/commit/57a770c4137f580d905def20f1b80c462253c956), [DnaCalc fdb192345](https://github.com/DnaCalc/DnaCalc/commit/fdb192345299e68f04051fa6f9397d2d4110a3fe).

An array written as a constant has at most 65,536 cells. The list of RTD values that a host can ask for keeps the latest 65,536. Most of our programs never asked for it, so it grew without end.

Test: `rtd_values_that_nobody_asks_for_are_not_all_kept`.
