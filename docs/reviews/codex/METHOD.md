# How to catch a difference that two paths share

## First look back, 2026-12-29 13:31 UTC

The most useful comparisons asked what **should have stayed the same**. Both VBA engines wrote to the same wrong array element. A form edit preserved source bytes but changed what the source said. A table respected a fixed limit on a number and ignored it on a formula with the same value.

These are elapsed windows between recorded checkpoints, not exclusive testing hours. The earlier session mixed activities and did not record a timer per test. Count each report once, by publication time.

| UTC | Work in the interval | New proven findings |
|---|---|---:|
| 09:33–10:10, 37 min | VBA arguments and initial workbook review | 2 VBA |
| 10:10–10:30, 20 min | Form round trip and workbook text | 1 form, 2 workbook |
| 10:30–11:13, 43 min | Engine summaries, recorded numbers, platform changes | 0 |
| 11:13–11:40, 27 min | Imported ranges, equation display, reference checker | 3 |
| 11:40–12:37, 57 min | Workbook batches, names and buttons | 2 |
| 13:15–13:31, 16 min | New App rows, trial restrictions, capture counts and VBA library edits | 2 App |

No report was rejected or verified repaired. Do not count the displayed `@` changes (dc-v3ikr.68, dc-hkebk), the partial spill edit refusal (dc-v3ikr.53) or the recorded AutoFilter differences again. The nested name cut still needs Excel. The gap between sessions is not testing time.

**A missed case:** `a9a730e6d` repaired an App field that stayed behind when its cell moved. Checking the table's row count, values and formulas alone would miss it. Place a bound field below a table, insert above totals and compare both its anchor and saved page address with the moved cell, through Undo, Redo and reopen. The neighbouring A6/A7 case now agrees. `9d679613e` also refreshes completion names after a library changes. Checking a single, cold lookup cannot catch stale names. Its changed-library test passed.

**Sensitivity check:** in an unpublished copy of `formula_limit` I deliberately expected a refusal only on the combined path for `=2+1` at a limit of 3, omitting the known failure. Both paths accepted it. The check failed on `[true, true]` versus `[true, false]` as required.

## Two trials from the first review

1. Compare combined and separate edits with the same final meaning. Check an independent property after both, such as an unchanged neighbouring cell.
2. Compare reference text at entry, after editing and after saving. Change one qualifier, fixed endpoint or spelling to distinguish a change in notation from a change in meaning.

## Second look back, 2026-12-30 00:02 UTC

**Keep both comparisons.** Since 13:31 the two indexes gained 80 proven findings: 40 by 17:33, 28 more by 21:33, five by the 22:00 handoff and seven by 00:01. These [samples](STATE.md) include builds and overlapping work. They do not measure the cost of all 80 findings.

| Activity on Dec 29 (UTC) | Elapsed | New findings in sample |
|---|---:|---|
| Combined vs separate edits, 13:42–48, 14:08–15, 17:33–47 | 27 min | 3: [paste](paste-header.md), [copy](sumif-copy.md) and [Undo before calculation](undo-iteration.md) |
| Reference controls, 13:33–38, 13:49–54, 14:16–24 | 18 min | 3: [checker warning](whole-reentry.md), [named range](named-span.md) and [view binding](whole-binding.md) |
| Compare readers of the same name, 23:53–00:00 | 7 min | 1: [drop-down](renamed-choice.md). Both totals, validation and formatting followed the change in the host trials. |
| VBA loop counters, 23:53:07–23:54:40 | 93 s | 0 in 360 completed comparisons |

**Repairs and double counting.** Verified 15 repairs, none rejected. The original Price paste now works, but `Total` inside `SUBTOTAL` still fails. Keep that report open. The changed DCOUNT also appeared when typing the old value back, so it does not establish a separate Undo fault. The empty list on reopening repeats [manual-list](manual-list.md). The missing highlights follow the [painting policy](../../../crates/calc-host/src/conditional.rs#L13-L18).

**Missed regression:** [CalcVBA's counter repair](https://github.com/DnaCalc/CalcVBA/commit/af2402c18b9b9354f2b157d2e8ae933a33348e13) fixed a loop that advanced without updating the caller's typed variable through a ByRef Variant. Check the caller after the loop as well as the values visited inside it. The 360 neighbouring cases used typed parameters, with a parenthesized copy as the control.

**Sensitivity:** changed only the expected reopened total in an unpublished copy of the working drop-down control, from 44 to 43. Both engine runs flagged the actual 44.

**One trial for next time:** after renaming, give the old name to a different amount and compare two users of the original name. Repeat with a reopen before the edit. Record time and count only faults or false alarms that a formula-only check missed. Keep the extra comparison if it distinguishes one in the next sample of supported edits. Otherwise drop it.
