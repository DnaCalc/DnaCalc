# DNA Calc reports convergence while two cells still change

One cell gains 1 and another loses 1 on every pass. Their total stays the same. With a change limit of 0.5, DNA Calc stops after one pass and reports **Converged, residual 0**. Adding `=B3` outside the calculation makes it run all five passes. The array never reads that extra cell.

This extends the [recorded fixed array difference](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#when-only-the-second-cell-keeps-changing). It adds no separate count. The [Excel recording](../../../crates/calc-host/tests/fixtures/engine/ms-dotorder-readsum/excel.json) has two cells and a changing sum. The three-cell comparison and the check of Inspector's data below are independent DNA Calc tests. I did not run Excel or the Inspector window.

## A total of 60 hides two wrong counts

1. On a blank sheet in Automatic, enable iteration. Set Maximum Iterations to 5 and Maximum Change to 0.5. Enter 0 in A1.
2. Select B1:B3 and enter `=IF(A1,B1:B3+{0;1;-1},{10;20;30})` as **one fixed array** with Ctrl+Shift+Enter. Enter `=SUM(B1:B3)` in F1. Check that B1:B3 contain 10, 20 and 30.
3. Change A1 to 1. Read B1:B3 and the iteration report. Calculate the workbook once more without changing a cell.
4. Repeat on a fresh sheet, adding `=B3` in G1 before changing A1.

| G1 | B1:B3 after the switch | After Calculate | Iteration report each time |
|---|---|---|---|
| Empty | 10, 21, 29 | 10, 22, 28 | 1 pass, Converged, residual 0 |
| `=B3` | 10, 25, 25 | 10, 30, 20 | 5 passes, Maximum iterations, residual 1 |

F1 gave 60 in every reading. The [workbook setting](../../../crates/calc-skin/src/workbook.rs#L788-L799) says to repeat until no value changes by as much as the maximum change, or the pass limit is reached. B2 and B3 each change by 1, so the second row is expected in both runs.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh fixed_array_convergence target/fixed-array
```

The [case](cases/entry.rs#L2000-L2047) uses Classic's workbook port. It checks the calculated cells, the total, the change limit and the calculation number of the [report Inspector reads](../../../apps/dna-view-inspector/src/audit.rs#L531-L542). The final comparison fails on a clean isolated Linux x86-64 build of `9dfabff335557760d2d969c2a675be985edb9504`. The [text export](../../../apps/dna-view-inspector/src/export.rs#L392-L398) uses the same fields.

## The stopping test sees the first cell and the total

DNA Calc [stores a fixed array as a filled range](../../../crates/calc-engine/src/recalc.rs#L10979-L10985). It [takes the first cell](../../../crates/calc-engine/src/spill.rs#L110-L128) as the formula result and [keeps the other values separately](../../../crates/calc-engine/src/recalc.rs#L10780-L10815). The [stopping test](../../../crates/calc-engine/src/recalc.rs#L7335-L7394) compares the formula results, including other formulas that read the array. The [calculation contract](../../architecture/RECALC_CONTRACT.md#L184-L194) describes that scalar limit. Here neither B1 nor F1 changes. G1 gives the test a result that changes by 1.

In 240 further trials I varied direction, whether the first or second cell gained 1, reopening before the switch, the pass limit (2 or 5) and the change limit (0.5, 1 or 2). F1 was empty, the total, the last cell, the sum of the last two or the count. With the first cell unchanged and no separate result changing, 64 trials stopped early at 0.5 or 1. In another 32 the limit of 2 allowed the stop but the report still gave 0. The other 144 gave 1 and the expected pass count. The same split held on Calculate and Calculate All. I checked the settings, array bounds, formulas and values in 480 XLSX files saved after the switch and after Calculate. **128 files contained the early results.**
