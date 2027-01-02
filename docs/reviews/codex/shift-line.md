# Delete moves a formula but leaves its sparkline behind

**E2 says 11 and its line rises to 47.** Delete a cell and shift up just after adding the lines. The formula moves up but the chart in the deleted cell stays there. Saving and reopening preserves the mismatch. Reopening **before** Delete makes DNA Calc refuse the same command instead.

## A change to C11 exposes the switch

Use a blank Classic sheet. Put 29, 29, 47 in both A10:C10 and A11:C11. Put `=C10` in E2 and `=C11` in E3. Insert two line sparklines separately, one in E2 for A10:C10 and one in E3 for A11:C11. Each formula gives the last count in its own series.

1. Without reopening, select E2 and choose **Delete → Shift cells up**. E2 now holds `=C11` and shows 47. Its line still ends at 47. E3 has lost its formula but still has a line.
2. Save as XLSX, reopen, change C11 to 11 and reopen the saved result. Check **Edit Single Sparkline's Data** for each line.

| Cell | Formula and result | Saved sparkline source | Points |
|---|---|---|---|
| E2 | `=C11` gives **11** | `Sheet1!A10:C10` | 29, 29, **47** |
| E3 | Empty | `Sheet1!A11:C11` | 29, 29, 11 |

Change C10 instead and the chart in E2 falls to 11 while the formula stays at 47. Undo immediately after Delete restores both pairs. Redo separates them again. If you have to shift cells, **add the lines after the shift**. Deleting an entire sheet row is a different command that affects other columns too.

## The check uses the file that opened, not the sheet you see

The [dialog](../../../apps/dna-kit/src/dialogs/insert_delete.rs#L126-L132) sends a rectangle and a direction. [Shift cells](../../../crates/calc-skin-host/src/batch.rs#L2624-L2672) and [whole rows or columns](../../../crates/calc-host/src/sparklines.rs#L269-L329) take different paths. A cell shift [checks for objects](../../../crates/calc-host/src/shift.rs#L95-L103) before [moving formulas](../../../crates/calc-host/src/shift.rs#L291-L328). It promises to refuse a move it cannot carry out safely.

* The [location check](../../../crates/calc-host/src/shift.rs#L445-L453) reads [the opened package](../../../crates/calc-doc/src/load/mod.rs#L1194-L1200). It gets `sqref` from the [saved worksheet](../../../crates/calc-doc/src/load/places.rs#L40-L54) and applies [whole-row and whole-column edits](../../../crates/calc-host/src/conditional.rs#L392-L438). It misses a line added since opening. A line cleared since opening can still block the command.
* The [live check](../../../crates/calc-host/src/shift.rs#L464-L471) considers the data and dates. Neither moves here. Nothing moves the new line's location. This differs from the repaired [Skip blanks](skip-line.md) and [Fill Right](filter-line.md) cases. There is no copy or filter.
* A [second check](../../../crates/calc-host/src/shift.rs#L518-L528) reads the **saved** extension formulas as names. [Relative names](../../../crates/calc-fml/src/reference/transform.rs#L3351-L3366) need [fixed coordinates on both axes](../../../crates/calc-fml/src/reference/transform.rs#L824-L832) to pass this check. With a line opened at E2, **Delete E3** can be refused even after clearing the line. In scratch copies changing only `Sheet1!A10:C10` to `Sheet1!$A$10:$C$10` allowed that shift. It still refused Delete E2.

The minimum safe outcome is to refuse before separating a line from its cell. Moving the line with the cell also satisfies the [native case](cases/entry.rs#L5019-L5063). [What Excel for Windows does](excel-questions/shift-line.md) remains a separate question.

## What TLC predicted, and what it missed

Reading the location check suggested comparing new and reopened lines. I supplied the command sequence and two possible checks. Before the worksheet run, [TLC](cases/ShiftLine.tla) chose two new lines, Delete at the first position, Undo, Redo, reopen and **change the first series**. The second record was now first but the first line still read the first series. TLC also predicted a refusal after removing the only line.

The first model expected Delete at the second position to work if the only saved line was at the first. The native run disagreed. The saved-reference check above explained that refusal. I added it to the model before testing the `$` copies. Of 512 paired trials, exactly 64 changed from refusal to acceptance. All had just the first line on opening and shifted the second position. Checking current locations instead passed `Together`, `NoGhost`, `Trend` and completion in 1,536 states. The model covers two records and assumes that the series stay outside the shift.

On both [9b7abea52](https://github.com/DnaCalc/DnaCalc/commit/9b7abea520b71983dcd3f4cf27f8936650cb6ee6) and [clean master b8d9089ae](https://github.com/DnaCalc/DnaCalc/commit/b8d9089aec4e80e5b43bfb0096bff7eabddbf32b) all 1,024 trials per build agreed with the revised model. Used all four directions, one or two cells across, both series edits, and every combination of saved and current lines. Refused shifts left the sheet alone. Accepted shifts also went through Undo and Redo.

* Of 320 accepted shifts, 192 left lines behind. In 64 files a number and the line in its cell disagreed after one edit. Of 704 refusals, 176 came after clearing every line. In 96 pairs the files saved just before opposite decisions were byte-identical.
* Checked 5,824 formulas and results and 3,072 chart references in 3,072 snapshots per build. All pairs matched part for part. All 104 whole-row and whole-column controls kept the surviving lines with the counts through Undo, Redo and reopening.

## All 64 trends can be wrong while the totals agree

[Lean](cases/ShiftLine.lean) checked a larger prediction before the multirow run. Delete the first formula with Shift cells up, then type that first formula in the vacant last cell. Now every cell has a formula and a line. If the lines stood still, the sums of the formula values and the final points must still agree for any list of counts. Change alternate series to end at 11 instead of 47. Every pair disagrees for an even length. For an odd length only the last pair agrees.

The Classic grid data confirmed this for 12 lengths from 2 to 64 with grouped and separate lines. Of 500 rows across 24 shifted lists, 488 showed the opposite trend. Both totals were **1,856** for 64 rows. The 48 controls without a shift or with lines added after shifting had no disagreements. Checked 3,288 formulas and results and 3,000 chart references in 144 more files per build. All pairs matched. These were native Linux workbook commands and grid queries, without browser input or live Excel.

## Run the case and model

```sh
bash docs/reviews/codex/cases/entry.sh shift_line target/shift-line
lean docs/reviews/codex/cases/ShiftLine.lean
mkdir -p target/shift-model
cp docs/reviews/codex/cases/ShiftLine* target/shift-model/
(cd target/shift-model && tlc -workers 1 ShiftLine.tla)
(cd target/shift-model && tlc -workers 1 -config ShiftLineCleared.cfg ShiftLine.tla)
(cd target/shift-model && tlc -workers 1 -config ShiftLineLive.cfg ShiftLine.tla)
```

Run separately. On both builds the native case failed only its final comparison: 47 and 11 instead of 11 and no line. The first two TLC runs should violate `Trend` and `NoGhost` respectively. The last checks the alternative.
