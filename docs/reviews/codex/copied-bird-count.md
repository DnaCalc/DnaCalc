# A copied worksheet still counts the original table

If a table and another tab share a name, a formula that uses both can keep reading the original table after **Move or Copy**. The copy shows 107 instead of 129, even after saving and reopening. Editing the original then changes the copy to 141.

## Reproduce in one workbook

1. Add a second tab named `Birds`. Put 100 in its A1.
2. On `Sheet1`, enter `Count` in A1 and 7 in A2. Make A1:A2 a table with headers and name it `Birds`.
3. In C1 enter `=SUM(Birds[Count])+Birds!A1`. In C2 enter `=SUM(Birds[Count])` as a check.
4. Copy `Sheet1` to the end of the workbook. Change A2 on the copy to 29. Undo, then Redo.
5. Save as XLSX, reopen and rebuild. Change A2 on the original `Sheet1` to 41.

| Step | Original C1 | Copy C2 | Expected copy C1 | Actual copy C1 |
|---|---:|---:|---:|---:|
| Copy | 107 | 7 | 107 | 107 |
| Edit copy | 107 | 29 | 129 | 107 |
| Undo | 107 | 7 | 107 | 107 |
| Redo | 107 | 29 | 129 | 107 |
| Reopen and rebuild | 107 | 29 | 129 | 107 |
| Edit original | 141 | 29 | 129 | 141 |

DNA Calc [gives the copy its own table and redirects formulas to it](../../../crates/calc-host/src/sheet_copy.rs#L252-L264). The copy's C2 correctly reads `Birds3[Count]`. Adding the constant from the second tab should give the same result as `=C2+Birds!A1`. In the saved worksheet C1 still says `SUM(Birds[Count])+Birds!A1`. Only the table reference should change. This is an internal consistency check. I did not run Excel.

## Run the case

From the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh copied_bird_count target/bird-check
```

The [case](cases/entry.rs#L1722-L1776) uses the [Classic command](../../../apps/dna-kit/src/dialogs/sheet_tabs.rs#L110) through the [workbook port](../../../crates/calc-skin-host/src/batch.rs#L1109-L1134), without a browser. It checks calculated numbers, comparing the totals by bits. On a clean isolated build of `09ef964092a49686e6350d52587d5b7d400c2697`, Linux x86-64, default automatic calculation, the final assertion fails. The control changes only the second tab's name and corresponding reference to `Nests`. Its copy reads `=SUM(Birds3[Count])+Nests!A1` and gives 129 at all four checks.

In 16 additional host runs I varied the tab name, whether the source was reopened before copying, and Automatic versus Manual followed by Calculate. All eight `Birds` and `BIRDS` runs gave 107. All eight `Nests` and `Birds2` runs gave 129. A separate `=C2+<tab>!A1` gave 129 in all 16. I checked the stored formulas and values in the automatic, newly authored files for all four tab names.

## Why the reference stays behind

[The table rename check](../../../crates/calc-fml/src/reference/structured.rs#L347-L359) looks at every token in a qualified reference. Calling [rename_table](../../../crates/calc-fml/src/reference/structured.rs#L248-L258) for `Birds` on just `Birds!A1` returns “A reference names the table with a workbook or worksheet before it”. Here `Birds` is the worksheet and `A1` is a cell. The same error on the full C1 formula prevents the separate `Birds[Count]` from changing. [Sheet copy discards the error](../../../crates/calc-host/src/sheet_copy.rs#L253-L257) and [keeps the original input](../../../crates/calc-host/src/sheet_copy.rs#L272-L287).

[Renaming a table](../../../crates/calc-host/src/tables.rs#L1901-L1911) passes the error back. This example needs no workbook names or second workbook, unlike [the cross-workbook case](copied-revenue.md).

## A pasted table passes the mistake to new rows

The two tables can agree at first. The copy saves the wrong formula for **rows that do not exist yet**.

1. Start again with 100 in `Birds!A1`. On `Sheet1`, enter `Count` and `Observed` in A1:B1 and 7 in A2. Make A1:B2 a table named `Birds`.
2. Enter `=SUM(Birds[Count])+Birds!$A$1` in B2. Copy A1:B2 and use Paste Special, All at D1. Both B2 and E2 give 107.
3. Save as XLSX, reopen and rebuild. Enter 13 in D3 to extend the copy. Both E2 and the new E3 should give 7 + 13 + 100 = 120. Both give 107.
4. Change A2 in the original to 41. B2 should now give 141. E2 and E3 change to 141 too. With the second tab named `Nests` instead, both stay at 120.

Run the [case](cases/entry.rs#L1778-L1822) with the same tools as above:

```sh
bash docs/reviews/codex/cases/entry.sh pasted_bird_column target/bird-check
```

On `416aede2009f95859df2640ae78ddcfd5d7de0b6` the final assertion fails. [Paste](../../../crates/calc-host/src/copy.rs#L1964-L1978) also discards the table rename error. It uses the same rewrite for [the table's formula rule](../../../crates/calc-host/src/copy.rs#L2335-L2343) as for the cells. The XLSX table `Birds3` contains `SUM(Birds[Count])+Birds!$A$1` in `calculatedColumnFormula`. [Adding a row](../../../crates/calc-host/src/tables.rs#L329-L354) reads that rule. The `Nests` file has `SUM(Birds3[Count])+Nests!$A$1` there.

In 64 further trials I changed the copy's 7 to 29, used Undo and Redo, reopened, resized the table and entered 13. I tested both whole-table paste and worksheet copy, with and without quotes around the tab name. All eight sums with `Birds` or `BIRDS` as the tab gave 107 instead of 142. In 16 more trials using `Birds[@Count]` or just `[@Count]`, the new row gave `#VALUE!` instead of 113. The original table has no third row. All 32 trials with `Nests` or `Birds2` and the eight remaining direct-cell controls worked. A second save, reopen and rebuild after editing the original preserved every result.
