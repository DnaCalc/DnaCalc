# A chart keeps the old table rows

Insert a blank row well below a reopened table, then type a new count under the table. The total includes the new count, but the chart leaves it out. Shorten the table instead and the chart keeps plotting a count that no longer belongs to it. **Saving and reopening preserves both mistakes.**

## Reverse two edits

1. Put `Count`, 7 and 13 in A1:A3. Make A1:A3 a table with headers named `Birds`. Put `=SUM(Birds[Count])` in C1. Insert a column chart over A1:A3. Save as XLSX and reopen.
2. Insert an entire row at row 50, below the data and chart. Type 43 in A4. The table grows to A1:A4.
3. Start again from the same file. Type 43 first, then insert row 50. Save and reopen both results.
4. For the reverse case, include 43 in the table and chart from the start. Instead of typing, use **Resize Table** to shorten A1:A4 to A1:A3. This leaves 43 in A4. Try both orders again.

| Table change | Total in either order | Expected points and actual if row 50 inserted last | Actual if row 50 inserted first |
|---|---:|---|---|
| Add 43 | 63 | 7, 13, 43 | 7, 13 |
| Drop the last row | 20 | 7, 13 | 7, 13, 43 |

Row 50 moves neither the table nor the chart. DNA Calc [says a chart reading the full column follows the table](../../../crates/calc-host/src/tables.rs#L484-L487). The [Excel 16.0.20625 recording](../../../crates/calc-host-vba/tests/fixtures/table-follow/answers.tsv#L1-L31) shows the series extending on entry and resize. It does not include the unrelated row insertion. The test checks that the two orders agree in DNA Calc. I did not run Excel.

## Run the case

From the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh chart_after_row_insert target/chart-rows
```

The [case](cases/entry.rs#L1892-L1951) uses the workbook port behind Classic's [chart](../../../apps/dna-grid/src/charts.rs#L253-L260) and [insert](../../../apps/dna-kit/src/dialogs/insert_delete.rs#L126-L128) commands. It reads the table bounds, calculated sum and chart points before saving and after reopening with rebuild. The final assertion fails on a clean isolated build of `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`, Linux x86-64, automatic calculation. The inputs are fixed.

In 16 pairs of saved workbooks, **only `xl/charts/dnaChart.xml` differed** between the two orders. After growth the wrong series still read `Sheet1!$A$2:$A$3`. After shortening it still read `Sheet1!$A$2:$A$4`. Changing A4 to 71 after reopening moved the total to 91 in the first case without adding a point. In the second case the last point changed to 71 while the total stayed 20.

I varied column and line charts, growth and shortening, and inserting or deleting row 50 or column 50. All 32 trials with the unrelated edit first, including Undo followed by Redo, kept the old series. All 48 controls worked: reverse the order, undo the unrelated edit or save and reopen **between** edits. In a separate two-column survey, inserting a row on another sheet also left both labels and values one row short.

## Where the chart stops following the cells

**Hypothesis:** [the workbook records row and column edits](../../../crates/calc-host/src/command.rs#L1688-L1689) so [an opened chart can translate its original references](../../../crates/calc-host/src/chart.rs#L1604-L1616). [The table edit skips that chart](../../../crates/calc-host/src/tables.rs#L601-L621) whenever the list has any entry, even one on a different sheet. The edit still succeeds. [Typing underneath](../../../crates/calc-host/src/tables.rs#L2263-L2271), [resizing](../../../crates/calc-host/src/tables.rs#L1734-L1746) and [adding a row at the end](../../../crates/calc-host/src/tables.rs#L1520-L1522) all reach that check.

By contrast, [shifting cells inside a chart's source](../../../crates/calc-host/src/shift.rs#L667-L676) can explicitly ask for a save and reopen, as [the existing test](../../../crates/calc-host/tests/table_edits.rs#L287-L312) expects. The [earlier title case](chart-label.md) concerns a newly linked title. Here no one edits the chart.
