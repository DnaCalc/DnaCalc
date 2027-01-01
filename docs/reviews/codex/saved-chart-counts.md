# A new chart plots two counts but saves only one with the series

**The sheet and the chart show 11 and 20. In the XLSX file the chart's own copy of the data contains only 11.** A reader using those saved points misses 20. DNA Calc can still read both numbers from the worksheet when it reopens the file. I did not test another viewer.

## A two-cell example

1. Enter `=SEQUENCE(2,1,11,9)` in A1. Select A1:A2 explicitly and insert a column chart. Both points appear in the live series.
2. Save as XLSX. In `xl/worksheets/sheet1.xml`, A1 and A2 have values 11 and 20. In `xl/charts/dnaChart.xml`, the series refers to `Sheet1!$A$1:$A$2`. Its `c:numCache` declares two points but contains only `c:pt` index 0 with value 11. Index 1 is absent.
3. Reopen and rebuild. Saving a copy without editing still omits 20. Enter 97 in unrelated E1 and save a copy. Now the chart part includes both 11 and 20. Undo that edit and save another copy. Only 11 remains in the chart part. The live series and the worksheet have both numbers throughout.

This is separate from [Insert Chart making no series](chart-spilled-counts.md). Here the chart has the right reference and both live points from the start. No one-cell selection or automatic expansion is involved.

## The two writers disagree on the same cells

Start with 71 and 74 typed in A1:A2 and chart both. In one trial save and reopen at this point. In both, clear A1:A2, enter the formula above and save. Both worksheets now have the same numbers and formula. Only the chart opened from a file gets both points in its saved copy.

The [save rule](../../../crates/calc-doc/src/save/chart.rs#L1875-L1902) calls for a point per nonempty cell. A [new chart](../../../crates/calc-doc/src/save/chart/create.rs#L1171-L1179) gets its points from [cache_of](../../../crates/calc-doc/src/save/chart/cache.rs#L198-L214). [point](../../../crates/calc-doc/src/save/chart/cache.rs#L236-L243) returns nothing when A2 has no input of its own. It never checks the number A1 put there. The [refresh for an existing chart](../../../crates/calc-doc/src/save/chart.rs#L1077-L1097) skips new charts. Its [reader](../../../crates/calc-doc/src/save/chart/cache.rs#L130-L141) does check calculated values for cells without their own input.

The existing tests cover [an ordinary formula in a new chart](../../../crates/calc-host/tests/report_objects.rs#L705-L721) and [changed or hidden values in an existing one](../../../crates/calc-host/tests/kept_in_charts.rs#L665-L699), the latter from dc-8gszy. Neither asks for the second cell of one formula's result in a new chart.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh saved_chart_counts target/saved-chart-review
```

The [case](cases/entry.rs#L3301-L3343) compares the two histories. It verifies the calculated worksheet values and live series, then reads the [saved points](../../../crates/calc-doc-model/src/chart.rs#L36-L43) separately. The last comparison fails on clean isolated master `60257dfb0e37198e07772383525fb6a2a08279c1`, Linux x86-64. Classic workbook commands, no browser or live Excel run.

I checked 108 trials with two or five counts across or down, column, line and bar charts, with and without the first cell in the series. I changed the step from 9 to 13 while keeping the first count at 11, checked Undo, Redo and full calculation, and saved both versions again after reopening. **All 72 files from the 18 trials combining a new chart and SEQUENCE lacked points.** In 24 the series held none of its values. All 360 controls worked, including the same sheets with separate formulas. Independent XML checks found 1,728 correct worksheet values and 1,368 correct and 216 missing chart points in 432 files. The live series always agreed with the sheet.
