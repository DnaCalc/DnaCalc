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

Related paths to check: [copying a whole table](../../../crates/calc-host/src/copy.rs#L1964-L1978) and [renaming a table](../../../crates/calc-host/src/tables.rs#L1901-L1911). The latter passes the error back. This example needs no workbook names or second workbook, unlike [the cross-workbook case](copied-revenue.md).
