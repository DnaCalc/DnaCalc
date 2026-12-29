# A PowerShell table export stops when the address names Sales

**Open · 2026-12-29 · DNA Calc libraries**

A script that names its only sheet explicitly works while that sheet is named Sheet1. After renaming it Sales, writing to `Sales!C4` stops with a complaint about `Sales!C4:ExcelErrorRef`. The original row remains. The script never asked for a cell called ExcelErrorRef.

## Reproduce

Run from the repository root on Linux x86-64 with Rust, .NET 10 and PowerShell 7.6:

```sh
bash docs/reviews/codex/cases/powershell.sh table-address
```

With the [0.3.1 module](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.3.1) installed, run `pwsh -NoProfile -File docs/reviews/codex/cases/table-address.ps1`. The [case](cases/table-address.ps1) starts with a new workbook, one sheet and one object with Item Milk and Amount 17.

1. Use `Set-DnaCell` to put the headings Item and Amount and the row Bread, 29 in `Sheet1!C4:D5`. Check it through `Import-DnaTable`. Export the object to `Sheet1!C4`. It now reads Milk, 17.
2. Rename the sheet Sales. Reset the row through `Sales!C4:D5` and export to `C4`. It reads Milk, 17.
3. Reset the same row again. Change only the export destination to `Sales!C4`.

**Expected:** Milk, 17 again. Both addresses name the same cell. The exporter accepted a sheet name in step 1, and the direct write and import both recognise `Sales!C4:D5`. **Actual:** `Export-DnaTable` stops with `"Sales!C4:ExcelErrorRef" names no cells of this workbook`. The import still reads Bread, 29. Quoting Sales and using a sheet named West Coast both gave the same refusal.

## Which workbook answers the address question?

The [exporter](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L300-L303) asks a standalone formula for the bottom right corner. [That session](../../../crates/calc-ffi-formulas/src/session.rs#L24-L32) starts with Sheet1. I ran `=ADDRESS(ROW(Sales!C4)+1,COLUMN(Sales!C4)+1,4)` both ways. The workbook returned D5 and `Invoke-DnaFormula` returned ExcelErrorRef. Substituting Sheet1 reversed the answers. With just C4 both gave D5. The exporter appends the answer to its address even if it is an error.

Check other ways of naming the starting cell, including a workbook name. This failure needs neither the second sheet nor the date formatting in the [split export](split-table.md).

Tested release 0.3.1 and clean isolated master `588c3093ff7ac2e9d9e432896da5049fc68d2192`, Linux x86-64, Rust 1.94.1, .NET SDK 10.0.405, PowerShell 7.6.9, default en-US and automatic calculation. No external data, macros or random inputs. Checked prior reviews and the tracker. No Windows run.
