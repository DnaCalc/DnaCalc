# Undo restores the sale but leaves it out of another workbook's total

**Open · 2026-12-29 · DNA Calc**

Delete the last sale, let the summary update and undo the deletion. The sales workbook has all three amounts again. The summary still totals only two. **Calculate leaves it at 20 instead of 51.** Saving the summary writes the shortened formula to the XLSX file.

## Two open workbooks

1. In `sales.xlsx`, Sheet1, put 7, 13 and 31 in A2:A4.
2. In another window of the same program, in `summary.xlsx`, enter `=SUM([sales.xlsx]Sheet1!A2:A4)` in A1. It gives 51.
3. Delete row 4 of sales. Wait for the summary to show 20. Undo in sales. Calculate in the summary, save it and inspect the formula on reopening.

| Row deleted then restored | Formula's range after Undo | Calculated total | Range in saved summary |
|---|---|---:|---|
| 4, last sale | A2:A3 | 20 | A2:A3 |
| 2, first sale | A3:A4 | 44 | A3:A4 |
| 3, middle sale | A2:A4 | 51 | A2:A4 |
| 4, Undo before the summary takes in the deletion | A2:A4 | 51 | A2:A4 |

**Expected:** all four end with A2:A4 and 51. The summary had no edits. The very same deletion and Undo give different formulas depending on whether the summary refreshed in between. In a second comparison, `=SUM(A2:A4)` in sales and a link to that single total both returned to 51. The result of summing the linked range is marked calculated, not stale. Deleting the first or last column of B1:D1 gave the same losses. Redo followed by Undo repeated them.

The acceptance condition of dc-c2k3y includes source Undo after deletions. The [existing Undo test](../../../crates/calc-skin-host/tests/macro_feed.rs#L2487-L2557) covers entry, insertion and rename. The [deletion example](../../../crates/calc-host-vba/tests/fixtures/between-books/following.txt#L3) deletes the middle row and does not undo it. The missed refresh in dc-9420z was different: here the summary took in the change and kept the wrong reference even after Calculate. No equivalent prior report found. This expectation uses the project's own contract, not an Excel observation.

## Run the case

From the root with a fresh target directory, run [undo_linked_total](cases/entry.rs#L380) through the native workbook windows. It checks calculated number bits and exact formulas, then reads the formula from the reopened file. Both endpoint checks fail. The two controls pass.

```sh
bash docs/reviews/codex/cases/entry.sh undo_linked_total target/review-linked
```

Verified with an isolated clean build of `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux x86-64, Rust 1.94.1, automatic calculation, no random inputs. Reviewed `1de809b37`. Both dc-9420z tests passed. No desktop automation or Excel run.

**Hypothesis:** [follow_positions](../../../crates/calc-host/src/link_positions.rs#L200-L248) applies [moves_between](../../../crates/calc-host/src/command.rs#L1856-L1865) to the already shortened formula. [Undo maps deletion to insertion](../../../crates/calc-host/src/history.rs#L421-L445). Inserting after A3 cannot tell a total that always ended at A3 from one that used to reach A4. Check names and the summary's own Undo history too. In the larger comparison a direct reference to a deleted cell stayed `#REF!` after restoration.
