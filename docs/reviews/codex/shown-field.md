# Enter on an unchanged formula can switch table columns

**The Formula Bar can turn 29 into 11 when you press Enter without typing.** The two headings differ by a nonbreaking space. The rename itself keeps the right reference. Enter changes it. Undo brings back 29, but restoring the heading, saving, reopening and calculating in full do not.

This can also change the formula the table gives new rows. In the example below the only row looked right when the file was saved. After adding 32 rows the total was **726 instead of 1,878**.

## Reproduce the switch

1. Put `Count` and `Finch` in A1:B1, and 11 and 29 in A2:B2. Make A1:B2 a table named `Birds`, with headers. In D2 enter `=Birds[@Finch]`. It shows 29.
2. Replace `Finch` in B1 with `Count` followed by one **nonbreaking space** (U+00A0). For example, copy the text between these two bars: `|Count |`. D2 still shows 29.
3. Open D2 in the Formula Bar and press Enter without typing. D2 changes to **11**. Undo restores 29. Redo returns 11.
4. Put `Finch` back in B1. Save as XLSX, reopen, change B2 to 47 and calculate in full. D2 stays at **11**. Both `=B2` and `=SUM(Birds[Finch])` give **47**.

There is an earlier warning. Before step 2, put `=FORMULATEXT(D2)` in H2 and `=INDIRECT(MID(H2,2,255))` in E2. After the rename, E2 already reads **11** while D2 still reads **29**. The Formula Bar and H2 agree character for character. Reading that text back selects the wrong field.

An ordinary space at either end worked. With a nonbreaking space, putting the heading inside its own brackets, as in `=Birds[@[Count ]]`, kept the second column **for that entry**. The [pointing repair](../../../apps/dna-formula-ui/src/editor.rs#L225-L231) adds those brackets when generating a reference from a selection. This example starts with an ordinary formula and never points at a cell.

In 60 further checks on 3c1c35be0, I varied the position of the space and the spelling entered. Leading and trailing U+00A0, U+2009, U+202F and U+3000 all triggered the fault. Ordinary spaces and spaces inside the word did not. Of 32 cases where E2 read the wrong column, entering the displayed text switched D2 in 16. Entering a bracketed reference in the other 16 kept D2 right, but E2 still read the wrong column. Even an explicitly bracketed formula can lose its brackets when displayed again.

## The counterexample with no visible change in the counts

Reading the display and input code suggested a mismatch. I gave [TLC](cases/ShownField.tla) the hypothesis that a bare space at the edge disappears on input, while brackets preserve it. TLC did not read Rust. Before the worksheet run it found `N` for the indirect check, `N U` for the formula itself and `N U R` for a switch that survives undoing the rename by hand.

For `Silent` I asked for equal starting counts, then a reopen immediately before the last edit. TLC chose the order of the first three actions. The worksheet reproduced this trace:

| Step | Action | Stored field of D2 | D2 | E2 | B2 |
|---|---|---|---:|---:|---:|
| Start | Both counts are 11 | B, Finch | 11 | 11 | 11 |
| N | Rename Finch to Count plus U+00A0 | B, padded Count | 11 | 11 | 11 |
| U | Press Enter on unchanged D2 | **A, Count** | 11 | 11 | 11 |
| R | Type Finch back in B1 | A, Count | 11 | 11 | 11 |
| P | Save and reopen | A, Count | 11 | 11 | 11 |
| B | Set B2 to 47 | A, Count | **11** | **11** | **47** |

The model treats reopening as preserving the field. I checked that assumption on the workbook. With `Preserve = TRUE`, all four checks and completion passed in 684 distinct states. That is a check of a proposed rule, not a repair to DNA Calc.

## The file changes at Enter

The [Formula Bar](../../../crates/calc-skin-host/src/query.rs#L1418-L1425) and [FORMULATEXT](../../../crates/calc-engine/src/read.rs#L3401-L3418) both use [the same display rule](../../../crates/calc-fml/src/assist.rs#L29-L64). [After `@`](../../../crates/calc-fml/src/reference/structured.rs#L225-L232), it treats every non-ASCII character as safe without another pair of brackets. The character is still in the displayed text. But the [reader](../../../crates/calc-fml/src/reference/structured.rs#L792-L797) trims whitespace after `@`, including U+00A0. [Lookup](../../../crates/calc-fml/src/reference/structured.rs#L103-L113) then finds an exact match in A. [INDIRECT](../../../crates/calc-fml/src/reference/text.rs#L268-L287) uses the same structured reference rules.

The [unchanged-entry check](../../../crates/calc-host/src/shown.rs#L66-L81) protects certain intersections and workbook qualifiers. The short spelling of this table reference alone does not qualify. Before Enter the worksheet XML has `Birds[[#This Row],[Count ]]` with the space. After Enter it has `Birds[[#This Row],[Count]]` without it. The table still has both distinct headings. This violates the existing [round-trip test's rule](../../../crates/calc-host/tests/round_trip.rs#L25114-L25125): “What is shown, entered again, is the same formula.” Preserving the field in displayed text would also address the earlier E2 discrepancy. Ignoring unchanged Enter alone would leave E2 wrong.

## New rows inherit the switch

Start again with both counts at 11 and include column C, headed `Double`, in the table. Enter `=[@Finch]*2` in C2 on its own so it becomes the [column formula](../../../crates/calc-host/src/tables.rs#L2695-L2727). Put `=SUM(Birds[Double])` in E1 and `=SUM(Birds[Finch])*2` in F1. Perform the rename, unchanged Enter on **C2**, restore and reopen. Both totals are 22. Add 11 and 29 in A3:B3. C3 gives 22 instead of 58. E1 gives **44**, F1 **80**.

[Lean](cases/ShownField.lean) checks the arithmetic for any number of added rows with a fixed difference between their counts. Each new row loses twice that difference. With a positive difference the totals agree only before the first addition. The proof assumes that the new rows use the switched formula. The experiment checked that assumption separately.

I used leading and trailing ordinary and nonbreaking spaces, with no re-entry, unchanged re-entry or explicit brackets. The first setup entered the formula and both checks together, which created no column rule even in the control. I separated C2 and verified the saved `calculatedColumnFormula` in all 108 snapshots of the 12 tables. At 0, 1, 2, 3, 4, 7, 8, 16 and 32 additions, the two switched tables gave all 16 predicted shortfalls. The other ten tables stayed correct. Across snapshots I checked 984 saved row formulas and results, including 146 incorrect new-row results.

## Run the checks

```sh
cases=docs/reviews/codex/cases
bash "$cases/shown-field.sh" target/shown-field
lean "$cases/ShownField.lean"
mkdir -p target/shown-model
cp "$cases"/ShownField.{tla,cfg} target/shown-model/
(cd target/shown-model && tlc -workers 1 ShownField.tla)
```

The [Classic case](cases/shown-field.sh) opens the Formula Bar, verifies the untouched draft and sends Enter to the editor. It also checks Undo and Redo when the formula changes. The expected failure on affected builds is the last comparison, for four of six cases. TLC stops at `Silent`. To see shorter traces replace `Silent` in the copied configuration with `Audit`, `Keeps` or `AfterRestore`. For the alternative use `INVARIANTS Audit Keeps AfterRestore Silent` and `Preserve = TRUE`.

On clean isolated master [9b7abea52](https://github.com/DnaCalc/DnaCalc/commit/9b7abea520b71983dcd3f4cf27f8936650cb6ee6) the [pointing case](cases/point-column.sh) passed. The unchanged Enter case still failed for all four nonbreaking-space combinations. The 108 saved tables in the new-row experiment matched the earlier 3c1c35be0 files part for part.

On isolated [b66f46f90](https://github.com/DnaCalc/DnaCalc/commit/b66f46f90e4bb5e4373346adf29633a67a616599) and [3c1c35be0](https://github.com/DnaCalc/DnaCalc/commit/3c1c35be0cfaeac36a497ed9d8bbdae43923e54b), I replayed all 60 permitted edit orders with two starting counts and four headings through the workbook port. All 6,880 observations per build matched the model, including 1,520 Undo and Redo pairs. In 480 histories, 160 showed an indirect disagreement just after rename. In 80, Enter switched D2 permanently. Of these, 20 still showed the right number at Enter. All 1,440 files per build matched part for part. I checked the formulas, results and both headings independently in the XML. These are native Linux checks. [The Excel for Windows question](excel-questions/resized-count.md#does-enter-keep-a-nonbreaking-space) is separate.
