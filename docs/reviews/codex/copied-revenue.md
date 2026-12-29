# A copied total follows the archive instead of the current sales

**Open · 2026-12-29 · DNA Calc**

Copying a worksheet to a workbook with its own `Sales` table makes a total defined by a workbook name show **91 instead of 36**. The copy ignores new sales and responds to changes in the archive. After saving and reopening the XLSX it still gives **71 instead of 48**.

## One sum in three places

1. Make `Data!A1:A3` a table named `Sales` with heading Amount and values 17 and 19. Enter `=SUM(Sales[Amount])` in C1. Give that same expression the sheet name `LocalRevenue` and the workbook name `Revenue`. Put `=LocalRevenue` in C2 and `=Revenue` in C3.
2. In another workbook create an Archive sheet with a `Sales` table of the same shape, with amounts 80 and 11. It has neither defined name. Copy Data after Archive and recalculate from scratch.
3. Change the second sale on the copy to 31, then the first archived sale to 60. Save a copy of the destination, reopen and rebuild.

| When | Direct sum | LocalRevenue | Revenue |
|---|---:|---:|---:|
| Source | 36 | 36 | 36 |
| Copied | 36 | 36 | **91** |
| Data!A3 = 31 | 48 | 48 | **91** |
| Archive!A2 = 60 | 48 | 48 | **71** |
| Reopened | 48 | 48 | **71** |

**Expected:** all three read the table that came with Data. DNA Calc calls it `Sales3`. Both C1 and `LocalRevenue` now say `=SUM(Sales3[Amount])`. The new `Revenue` still says `=SUM(Sales[Amount])`. No conflicting definition of Revenue existed to preserve. Naming just the archive table `Orders` kept all three totals correct. So did using the original sheet's explicit range instead of the table. The wrong result also occurred with `SUM(Sales)`, through a second name `=Revenue+0`, and when moving Data from a new two-sheet, macro-free workbook.

## Run the case

```sh
bash docs/reviews/codex/cases/macros.sh copied-revenue target/copied-revenue
```

The [case](cases/copied-revenue.txt) uses only the in-memory macro fixture. Both interpreter and JIT failed the comparison above on clean, isolated DNA Calc `0354694cb47f90a30077b521e7c3ef08512fc721`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation. No random inputs. No live Excel run.

The [existing recording](../../../crates/calc-host-vba/tests/fixtures/sheets-between-books/excel.tsv#L128-L159) shows a direct sum following `Items3` and a separate name referring to a cell. It does not answer this combined case. The expectation here follows from the [copy rule for tables](../../../crates/calc-host/src/sheet_copy.rs#L251-L265) and the two equivalent expressions. I found no earlier report. The remaining table difference recorded for dc-fa8cx concerns a table left in another workbook. This table travelled with the sheet.

**Hypothesis:** [cell formulas](../../../crates/calc-host/src/sheet_copy.rs#L273-L284) and [local names](../../../crates/calc-host/src/sheet_copy.rs#L477-L485) use the old-to-new table names. [Workbook names](../../../crates/calc-host/src/between_books.rs#L191-L232) enter [separately](../../../crates/calc-host/src/sheet_copy.rs#L523-L526) without that replacement. Check repeated copies and names used only in a chart or validation rule too.
