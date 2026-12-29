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

## Two changes to judge at the next look back

1. For combined workbook commands compare the same edits separately where their final meaning should agree. Check an independent property after both, such as the rule at the destination or an unchanged neighbouring cell. Track discrepancies that ordinary recalculation or Undo alone misses.
2. For references compare the entered or imported text with the text after the edit and after saving. Keep one control that differs in only a qualifier, fixed endpoint or spelling. Track real changes of meaning separately from documented changes of notation.

Next time record time and yield for each. Keep a method if it exposes a new fault or rules out a plausible false report that the usual comparisons cannot distinguish. Otherwise retire it after a full sample of the relevant changes.
