# Deleting a blank row turns falling sales into rising sales

**Open · 2026-12-29 · DNA Calc**

A sparkline changes from **30, 20, 11** to **10, 40, 80** after a blank row is deleted on a new sheet. The sum beside it still correctly reads 61. The wrong trend survives saving and reopening.

## One deletion, two series

1. Start a blank workbook. Add a worksheet named Sales. Leave row 1 empty. Type 30, 20, 11 in A2:C2 and 10, 40, 80 in A3:C3.
2. On the first sheet put `=SUM(Sales!A2:C2)` in A1 and a line sparkline for the same range in B1.
3. Delete row 1 of Sales. Undo, Redo, save a copy as XLSX, reopen it and rebuild. Repeat from scratch, this time saving and reopening once before the deletion.

| Step | Sum in both runs | Points without the extra save | Points when reopened first |
|---|---:|---|---|
| Before | 61 | 30, 20, 11 | 30, 20, 11 |
| Delete | 61 | **10, 40, 80** | 30, 20, 11 |
| Undo | 61 | 30, 20, 11 | 30, 20, 11 |
| Redo | 61 | **10, 40, 80** | 30, 20, 11 |
| Reopen | 61 | **10, 40, 80** | 30, 20, 11 |

**Expected:** the range moves up one row with the three amounts. The next three amounts move into its old address. The [save rule](../../../crates/calc-doc/src/save/author.rs#L1928-L1938) specifically includes edits on a different sheet named by the data. The normal worksheet formula follows the first row throughout.

## Run the case

```sh
bash docs/reviews/codex/cases/entry.sh sparkline_sales target/sparkline-sales
```

The [case](cases/entry.rs#L745) reads the recalculated total and [the points the grid receives](../../../crates/calc-skin-host/src/sparklines.rs#L102-L141), comparing numeric bits. It fails on clean isolated DNA Calc `487f6c21b10b0bd94f058cc0533047cc2b9bef87`, Linux x86-64, Rust 1.94.1, default host options, automatic calculation, no random inputs or Excel run. I checked the values sent for drawing, not a screenshot.

The [existing insertion test](../../../crates/calc-host/tests/report_objects.rs#L1535-L1555) starts with the sheet in the file. The tracker item dc-e5t02.7 covers renaming or deleting a sheet. Here the sheet keeps its name and only a blank row goes away. I found no prior report for this case.

**Hypothesis:** the [live rewrite](../../../crates/calc-host/src/sparklines.rs#L226-L246) resolves the sheet name against the workbook as first loaded, which did not include Sales. The [save pass](../../../crates/calc-doc/src/save/structural.rs#L2372-L2401) also uses the base model. Check the dates on a sparkline with a time axis too.
