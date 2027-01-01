# An unrelated edit hides a saved spill range from the grid

**In Manual mode, B2 and B3 still show 13 and 20, but the grid stops receiving the information that one formula fills both cells.** Undo does not restore it. Calculate does. The workbook itself reports B2:B3 throughout.

## Edit a cell outside the spill

1. Enter `=SEQUENCE(2,1,13,7)` in B2. Switch to Manual, save as XLSX and reopen without calculating.
2. Ask for B2:B3 through Classic's cell query. Both cells identify B2:B3 as the range filled by the formula.
3. Enter `97` in F1. Ask again, then undo the entry and repeat. Neither cell now identifies the range. The displayed numbers still come from the file.
4. Calculate the workbook. Both cells identify B2:B3 again. Calculating immediately after opening also prevents the loss.

The [workbook's range query](../../../crates/calc-host/src/state.rs#L1692-L1700) explicitly includes arrays still showing their saved values. Here the formula is unchanged, has no inputs and has no obstruction. Both cells should keep reporting the same range, even while the saved values are marked stale. The [test for dc-jxqs7](../../../crates/calc-host/tests/manual_spill_collapse.rs#L65-L89) covers a result already calculated in this session. This is a follow-up to the saved range repair in [36bf4f332](https://github.com/DnaCalc/DnaCalc/commit/36bf4f332d93db0171c929a17e102016f04ee304).

## The grid uses the range when writing a formula

Classic [collects filled ranges from the cells](../../../apps/dna-grid/src/lib.rs#L2675-L2680). When you point at a complete result while writing a formula, [membership in that list](../../../apps/dna-grid/src/lib.rs#L1577-L1579) lets it write `B2#`. The [existing browser case](../../../apps/dna-calc-preview/tests/smoke/cases.rs#L6490-L6509) distinguishes a complete result from a fixed selection. I tested the data sent to the grid, not a mouse gesture.

To check what the distinction means, I entered the two references separately with the sequence length in A1. `=SUM(B2#)` and `=SUM(B2:B3)` both gave 33. After changing the length from two to three and calculating, the first gave 60 and the second stayed at 33. Both formulas calculated correctly for the references entered.

## A saved value takes a different path after the first edit

The host [marks saved results as unverified](../../../crates/calc-host/src/project.rs#L444-L449) with a file value but no last calculated value. It [still displays the file value](../../../crates/calc-host/src/project.rs#L77-L87). The likely gap is the [check for a held array](../../../crates/calc-host/src/project.rs#L282-L293): it accepts a file value before the edit or a stale result with a last calculated value. Neither condition holds here. The [cell query](../../../crates/calc-skin-host/src/query.rs#L1451-L1454) passes that missing range on to the grid. A [blocked result whose members were cleared](../../../crates/calc-host/tests/manual_spill_collapse.rs#L91-L97) must stay empty.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh saved_spill_range target/saved-spill-range-review
```

On clean Linux x86-64 master `03e37729757a2e695cb038abdad1256a32ee4222`, the [case](cases/entry.rs#L2799-L2843) returned `[false, false]` after the edit and again after Undo. Both should be `[true, true]`. All checks of mode, displayed values and the workbook's range passed. No live Excel comparison.

In 64 trials I varied rows and columns, lengths 2, 3, 5 and 9, calculating before the first edit, and copying with or without the first cell. Across 4,928 cell readings through Paste Values, Undo, Redo and growth, 684 lacked the filled range. All numbers and workbook ranges agreed. I checked 800 values in the 64 saved files, including 272 pasted numbers. The values copied correctly.
