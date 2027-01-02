# Skip blanks can leave a sparkline showing another row

**The number updates but its chart can show a rise where the counts fell.** Including one empty cell in Paste Special can leave every sparkline in the destination reading its previous data. The wrong reference survives saving and reopening. Copy the filled column separately to avoid this in the examples below.

## One empty cell changes what D5 reads

Use a blank sheet in Classic. Put the following bird counts in the indicated rows. Leave E2 empty. Sparklines can share a cell with a number.

| Row | A | B | C | D | E | Data for the line in D |
|---:|---:|---:|---:|---:|---:|---|
| 2 | 29 | 29 | 47 | 47 | | A2:C2 |
| 5 | 29 | 29 | 47 | 17 | 31 | A6:C6 |
| 6 | 29 | 29 | 47 | | | |

1. Insert the two line sparklines separately. Enter `=SUM(D5:E5)` in G5.
2. Copy D2:E2. Select D5 and use **Paste Special → All → Skip blanks**. D5 becomes 47, E5 keeps 31 and G5 gives 78. Both lines still rise to 47.
3. Save as XLSX, reopen and change C5 to 11. Save and reopen again. Repeat from the start copying only D2, with the same options.

| Copied | D5:E5 | G5 | Saved source for D5 | Points after the edit |
|---|---|---:|---|---|
| D2 alone | 47, 31 | 78 | `Sheet1!A5:C5` | 29, 29, **11** |
| D2:E2 | 47, 31 | 78 | `Sheet1!A6:C6` | 29, 29, **47** |

Changing C6 instead moves only the second version of the line. With no original line in D5, the wider paste can leave it without a chart. With no line in D2, the wider paste can retain one that copying D2 alone removes.

## The paste drops all the sparkline changes together

The [dialog](../../../apps/dna-kit/src/paste_special.rs#L1149-L1155) passes Skip blanks to the [workbook](../../../crates/calc-skin-host/src/batch.rs#L1688-L1700). Paste [relocates each sparkline's range](../../../crates/calc-host/src/sparklines.rs#L1536-L1559) and prepares [one change for the sheet](../../../crates/calc-host/src/copy_metadata.rs#L836-L846). [Skip blanks](../../../crates/calc-host/src/paste.rs#L307-L325) removes that entire change if it finds even one cell to skip. It checks ordinary cell formats individually. The [filtered destination repair](filtered-rules.md) leaves hidden rows out when building the sparkline change. This example has no filter.

On `bdaaa0c6d` I changed only the range next to D5 in four scratch XLSX copies. Substituting row 5 for row 6 corrected both edits. Substituting row 6 for row 5 broke both controls. The source line, a second line in E5 and the total stayed unchanged. This identifies the stored reference as the reason the trend persists.

## What the models predicted

Reading the paste code suggested the fault. Before the worksheet test, [TLC](cases/SkipLine.tla) found a paste that left both the numbers and the visible points correct. It chose an old line reading row 6, an empty E2 and an edit to C5. The model prescribes Paste, Undo, Redo, reopen and one edit. Checking the range directly detects the problem immediately after Paste.

The shorter [native case](cases/entry.rs#L4812-L4856) needs no Undo or Redo. On a clean build of [master 2784ea83e](https://github.com/DnaCalc/DnaCalc/commit/2784ea83eab98821e79addeb38d9049fa4f29d93) it failed only at the final comparison: 11 for D2 alone, 47 with E2 included. The same case failed on `bdaaa0c6d`.

On `d7d1814c2`, `bdaaa0c6d` and `2784ea83e`, all 96 histories per build matched the model through 576 states. Checked the grid and print preview data as well as the workbook. Eight endings disagreed with applying Skip blanks cell by cell: two missing lines, four extra and two reading the wrong row. All 192 files agreed part for part across builds. The model with a per-cell decision passed all four checks and completion in 576 states.

**One blank can put a fall on the wrong site even if the total is right.** [Lean](cases/SkipLine.lean) checked a larger family before the multirow test. Start with each old line reading the next row and the last reading the first. The new lines should read their own rows. All series start at 29, 29, 47. If the old lines survive, changing one final count to 11 makes the preceding site show the fall. Exactly two charts now disagree with their own rows. Adding up their endpoints cannot catch it.

On `bdaaa0c6d` and `2784ea83e`, used 2, 3, 5 and 9 rows. Tried every placement of one blank in the adjacent column and every choice of which count to change after reopening. On each build all 119 pastes that skipped one blank misplaced the fall. All 357 controls worked: copy the chart column alone, fill the blank first, or turn off Skip blanks. The last option also clears the destination under the blank. Of 7,112 source and destination references in 476 saved files per build, 889 still pointed to the next row and 238 displayed a different endpoint. The sum of the last counts and the sum of the copied numbers were correct in every trial.

## Run the case and model

```sh
bash docs/reviews/codex/cases/entry.sh skip_line target/skip-line
lean docs/reviews/codex/cases/SkipLine.lean
mkdir -p target/skip-model
cp docs/reviews/codex/cases/SkipLine.{tla,cfg} target/skip-model/
(cd target/skip-model && tlc -workers 1 SkipLine.tla)
```

The native case expects both lines to end at 11. TLC should report `Trend` violated. To check the reference immediately, replace `Trend` with `Binding` in the copied configuration. To check the alternative, set `PerCell = TRUE` and list `Numbers Neighbour Binding Trend`.

Native Linux workbook commands, without driving a browser or a physical clipboard. [Windows Excel set 37](../codex-answers.md#L144) confirms the repair for [Skip blanks beside a sparkline](excel-questions/skip-line.md). On `10abf90b0` both lines ended at 11.
