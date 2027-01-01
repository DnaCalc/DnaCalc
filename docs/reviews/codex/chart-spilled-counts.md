# Insert Chart drops both selected counts

**Select two cells showing 20 and 29 and insert a column chart. DNA Calc creates a chart with no series.** Both values come from the formula in the cell above. An existing chart of the same two cells plots both numbers and tracks later changes.

## The order of two steps changes the chart

Use a blank sheet in Automatic calculation for each trial. Select **A2:A3 directly** whenever inserting the chart. Do not use Current Region.

1. Enter `=SEQUENCE(3,1,11,9)` in A1. It fills A1:A3 with 11, 20 and 29. Select A2:A3 and insert a column chart. The command succeeds but creates **no series**. Save, reopen and rebuild. The chart still has no series.
2. On the second sheet, type 11, 20 and 29 into A1:A3. Insert the chart. Clear Contents on A1:A3 and enter the same formula in A1. The chart plots **20 and 29**, before and after reopening.

In both files the sheet holds the same formula, range and three numbers. Only `xl/charts/dnaChart.xml` differs in this pair. In the first file there is no `c:ser` element. The second has one series referring to `Sheet1!$A$2:$A$3`. Change 11 to 13 in the formula. The first chart stays empty and the second plots 22 and 31.

## The chart command mistakes a filled range for an empty one

The [grid](../../../apps/dna-grid/src/charts.rs#L253-L259) passes the selected range to [Insert Chart](../../../crates/calc-skin-host/src/batch.rs#L2237-L2251). The [workbook](../../../crates/calc-host/src/session.rs#L3324-L3331) only [creates series](../../../crates/calc-host/src/chart.rs#L4297-L4304) when [data_region](../../../crates/calc-host/src/chart_source.rs#L62-L82) finds a cell with an entry of its own. The function's rule says a range with a value stands for itself. Both selected cells have values, but the only entry is in A1. The search returns no source. This is a different search from [Select Current Region](region-counts.md).

The same check runs when [changing a chart's source range](../../../apps/dna-grid/src/chart_ranges.rs#L148-L157). Here the [command refuses](../../../crates/calc-host/src/chart_design.rs#L1779-L1782) with “Select the cells the chart is drawn from.” Of 72 source changes, all 24 that kept only cells filled from elsewhere were refused. All 36 typed ranges and 12 that included the formula worked. I checked Undo and Redo for accepted changes and reopened all 72.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh chart_spilled_counts target/chart-spill-review
```

The [case](cases/entry.rs#L3265-L3299) checks calculated values, the chart count and the series before and after reopening. The last comparison fails on clean isolated master `60257dfb0e37198e07772383525fb6a2a08279c1`, Linux x86-64. Classic workbook commands, no browser or live Excel run.

I tried 120 pairs, with a column, line or bar chart, three or five counts, across or down and with or without reopening before insertion. Each row below covers 24 pairs.

| Selection | Insert before SEQUENCE | Insert after SEQUENCE |
|---|---|---|
| All counts | All | All |
| All except the first | All selected | **No series** |
| First cell alone | All | **First only** |
| Second cell alone | All | **No series** |
| Two really empty cells | No series | No series |

All 240 insertions succeeded. Undo removed the chart, Redo restored it and the same 72 differences remained after changing the counts, Undo, Redo, full calculation and reopening. I checked the references, series and sheet values in 480 XLSX files. Apart from the chart, the only difference within any pair was the order of two attributes on A1 when reopening before insertion.
