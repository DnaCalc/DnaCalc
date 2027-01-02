# Cut moves a formula but leaves its sparkline in the old cell

**After swapping two cells, one reports a rise of 18 over a line that falls by 18. The other reports a fall over a rising line.** The formulas are correct. The small charts still refer to the sites that used to occupy those cells. Saving and reopening preserves the mismatch.

If you need to rearrange the list, **move the formulas before adding the sparklines**. For an existing list, check each line's data range against its formula. Checking only the totals and last points can miss every wrong pairing.

## One move separates the two parts of a cell

1. In Classic fill A10:C11 with 29 in all six cells. In E2 enter `=C10-B10` and insert a line sparkline for A10:C10 in that same cell. In E3 enter `=C11-B11` and add a separate line for A11:C11. Both changes are zero and the lines are flat.
2. Cut E2 and paste in blank E4. **E4 gets the formula. E2 keeps the line.** Stop here to see the shortest failure. To swap the two formulas, cut E3 to E2, then E4 to E3. No formula overwrites another.
3. Save as XLSX and reopen. Set A10:B10 to 11, 47 and A11:B11 to 47, 11. Keep both C cells at 29. Save and reopen again.

| Cell | Formula after the swap | Change | Sparkline still reads | Last segment |
|---|---|---:|---|---:|
| E2 | `=C11-B11` | +18 | A10:C10 | 47 to 29, **−18** |
| E3 | `=C10-B10` | −18 | A11:C11 | 11 to 29, **+18** |

Without the moves the formulas and lines agree. Each series sums to 87, each ends at 29 and the changes sum to zero in both arrangements. Undo and Redo of a move restore and repeat the formula change. The line stays put throughout.

## The move skips the chart

[Classic Paste after Cut](../../../apps/dna-kit/src/paste_special.rs#L684-L698) and [dragging a range](../../../apps/dna-grid/src/range_drag.rs#L455-L466) submit the same `MoveRange` command. [The workbook](../../../crates/calc-skin-host/src/batch.rs#L711-L750) prepares a [whole-cell transfer](../../../crates/calc-host/src/merge.rs#L178-L206). The [paste plan](../../../crates/calc-host/src/copy.rs#L2702-L2719) passes the cut flag to the code for notes, links and sparklines. [Only a copy updates the sparklines](../../../crates/calc-host/src/copy_metadata.rs#L837-L850). This example moves no source data. A move must keep each chart paired with the same data, or refuse before separating it. Simply using the [copy rule](../../../crates/calc-host/src/sparklines.rs#L1536-L1554) can shift a relative reference instead.

The formula and chart already disagree in the live workbook. In `xl/worksheets/sheet1.xml`, E2 has `C11-B11`, but the sparkline at `xm:sqref` E2 still has `xm:f` `Sheet1!A10:C10`. **Exchanging only the chart locations** in 32 affected copies restored all 1,048 pairs on reopening. The reverse change broke all 1,048 pairs in 32 controls. No data, formulas or chart data ranges changed.

This is separate from [Delete and Shift cells](shift-line.md), which uses another command and can refuse after reopening. Cut accepted these moves both before and after reopening. [Microsoft describes sparklines as embedded in cells](https://support.microsoft.com/en-US/Excel/analyze-trends-in-data-using-sparklines). That page does not settle the precise Cut behavior. [Windows Excel question](excel-questions/shift-line.md#does-cut-move-a-sparkline-along-with-its-formula).

## What the model predicted before the workbook run

Reading the `!cut` check suggested the fault. I gave [TLC](cases/CutLine.tla) three sites with identical last counts and a spare cell. Could a list have **no missing charts, no missing counts and no wrong total**, but all three lines showing the wrong sites? The model tracks the source of each count and line. It allows up to four moves into the spare position, a reopen and one edit.

To replay TLC's violation of `Agrees`, put 29, 29, 47 in each row of A10:C12. Put `=C10`, `=C11` and `=C12` in E2:E4. Give each cell a line for its own row of data. The table shows which site each formula reads after each paste. The lines stay in order 1, 2, 3.

| Cut and paste | E2 | E3 | E4 | E5 |
|---|---:|---:|---:|---:|
| Start | 1 | 2 | 3 | |
| E2 to E5 | | 2 | 3 | 1 |
| E3 to E2 | 2 | | 3 | 1 |
| E4 to E3 | 2 | 3 | | 1 |
| E5 to E4 | 2 | 3 | 1 | |

Save and reopen, then change C10 to 11. The cells read **47, 47, 11** and the lines end at **11, 47, 47**. Both sums are 105. Classic gave exactly those results. TLC did not inspect Rust. With the alternative rule that takes the chart along, `Once`, `Together`, `Agrees` and completion passed in 8,664 states.

The native replay tried 120 move sequences, eight choices of which sites had lines and three choices of which site to edit. All 2,880 histories matched the stationary-chart model. In 1,800 the final locations or data sources differed from moving the charts. In 840, a number and its line's endpoint visibly disagreed after the edit. Checked 10,224 moves, 2,880 Undo and Redo pairs and 5,760 saved files. Of 90 histories with all three lines and the spare cell vacant again, 30 had a visible disagreement.

[Lean](cases/CutLine.lean) then checked the arithmetic of a stronger test. Reverse only the first two counts, keeping the last strictly between them. The last changes have opposite signs despite equal sums and endpoints. For symmetric pairs the two changes also cancel. This is the two-site example above. Three cuts swap entire blocks just as easily. In 32 trials with blocks of 1 to 64 cells, grouped or separate lines, new or reopened, **all 128 lines in each largest example had the opposite last change**. No errors in 16 trials without a move or 16 that inserted the lines afterwards.

## Run the checks

Native Linux on isolated [fbb38d980](https://github.com/DnaCalc/DnaCalc/commit/fbb38d980119cacbc6e856b179d112849060a2ba) and [cf102e720](https://github.com/DnaCalc/DnaCalc/commit/cf102e7201fd4f13f3dc873e228de0b7c5bf5c8e). The [short case](cases/entry.rs#L5129-L5178) uses Classic workbook commands and reads the numbers and line points supplied to the grid. No physical keys, browser or live Excel. Run these separately from the repository root:

```sh
cases=docs/reviews/codex/cases
out=target/cut-line
mkdir -p "$out"
cp "$cases"/CutLine.{tla,cfg} "$out/"
lean -DwarningAsError=true "$cases/CutLine.lean"
(cd "$out" && tlc -workers 1 CutLine.tla)
bash "$cases/entry.sh" cut_line "$out"
```

TLC reports `Agrees` violated. In the copied configuration set `TakeChart = TRUE` and add `Together` to the invariants to check the alternative. The native case prints the no-move, single-move and swap results before failing the final comparison on both builds.
