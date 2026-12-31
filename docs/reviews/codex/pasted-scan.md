# SCAN gives 2 instead of 9 before a copy

Change the number 7 to the text “7”. DNA Calc gives 2 for the next running result where Excel for Windows keeps 9. Paste Values copies the 2 correctly. After changing the input back to a number, **the formula shows 9 and the copy still holds 2**, even after reopening and rebuilding the calculation.

This extends the [recorded SCAN difference](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#the-same-displayed-input-can-change-the-next-calculation). It adds no separate count. The Excel recordings cover the change to text. I tested the copy, subsequent edits and saved files in DNA Calc only.

## The difference appears before copying

1. Open [the two-input workbook](../../../crates/calc-host/tests/fixtures/engine/ms-rollgrid-sum/book.xlsx) in Automatic. A1:A2 hold 7 and 1. D1 contains `=SCAN(0,A1:A2,LAMBDA(p,v,IF(v=1,SUM(p,2),v)))`. It puts 7 in D1 and 9 in D2. F1 uses REDUCE with the same arguments and gives 9.
2. Enter `="7"` in A1. D1 now contains text. In [Excel 16.0.20729.20116](../../../crates/calc-host/tests/fixtures/engine/ms-rollgrid-sum/excel.json#L5-L10), step 1 changes F1 to 2 and leaves D2 at 9. DNA Calc changes both to 2.
3. Copy D2 and use Paste Special, Values in H2. Enter the number 7 in A1. Save, reopen and rebuild. Compare D2 and H2.

| Calculation | Excel D2 with text | DNA Calc D2 with text | DNA Calc H2 after reopening |
|---|---:|---:|---:|
| SUM with A1:A2 | 9 | 2 | 2 |
| [Replace SUM with `p+2`](../../../crates/calc-host/tests/fixtures/engine/ms-rollgrid-plus/excel.json) | 9 | 9 | 9 |
| [Pass `VSTACK(A1,A2)` to SCAN](../../../crates/calc-host/tests/fixtures/engine/ms-rollgrid-sumforce/excel.json) | 9 | 9 | 9 |

In 48 trials I varied those three formulas, copying D2 or D1:D2, restoring the number before or after copying, reopening before copying, and Automatic or Manual with Calculate. Undo removed the copy and Redo restored it. The eight copies made from the range with SUM while A1 held text saved 2 in H2. The other 40 saved 9. All 48 XLSX files kept the original formulas and 9 in D2 and F1. In both calculation modes, when I copied D2 alone without an intervening reopen, the unpacked files for the two orders of copying and restoring differed only in H2's number.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh pasted_scan_result target/pasted-scan
```

The [case](cases/entry.rs#L2049-L2098) opens all three recorded workbooks through Classic's workbook port. It checks that D2 and F1 have calculated results and H2 holds a number immediately after the paste and again after reopening. On a clean isolated Linux x86-64 build of `603d84bf3195ae0c9b225df9341844f89a0e9cc0`, the final comparison fails only for SUM on A1:A2: 2, 2, 2 instead of 9, 2, 9 for SCAN, REDUCE and the saved copy.

## SCAN shows the value but passes the reference on

DNA Calc [takes each cell of a range as a reference](../../../crates/calc-func/src/catalogue/lambda_helpers.rs#L114-L137). The first call returns that reference. SCAN [reads its value for D1 but keeps the original return](../../../crates/calc-func/src/catalogue/lambda_helpers.rs#L581-L608) for [the next call](../../../crates/calc-func/src/catalogue/lambda_helpers.rs#L551-L553). [SUM skips text in a referenced cell](../../../crates/calc-func/src/catalogue/aggregate.rs#L15-L19), leaving just 2. The separate [ISREF recording](../../../crates/calc-host/tests/fixtures/engine/ms-rollgrid-probe/excel.json) distinguishes the two: Excel gives FALSE for SCAN's previous result, DNA Calc gives TRUE. REDUCE and [an explicit starting reference](../../../crates/calc-host/tests/fixtures/engine/ms-rollgrid-seedcell/excel.json) need separate treatment.

In a second experiment I arranged six counts into rows or columns and read them back as a list. With `7, 1, 13, 1, "29", 1`, passing the list's worksheet reference `A10#` to SCAN gave 2 at the end. Supplying the same TOCOL or TOROW formula directly gave 31. The totals were 46 and 75. The difference remained whether the last 1 came from a sixth observation or from padding. I have no Excel recording for those longer lists.
