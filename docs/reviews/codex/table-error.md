# Exporting a price error turns it into text and hides it from SUM

**Open · 2026-12-29 · DNA Calc libraries**

PowerShell reads an error in the first price and 17 in the second. Exporting those two rows in the same worksheet leaves a plausible **total of 17**, with no warning that one price failed. The changed cell type and total survive an XLSX round trip.

## Reproduce

From the repository root on Linux x86-64 with Rust, .NET 10 and PowerShell 7.6:

```sh
bash docs/reviews/codex/cases/powershell.sh table-error
```

With the [0.3.1 module](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.3.1) installed, run `pwsh -NoProfile -File docs/reviews/codex/cases/table-error.ps1`. The [case](cases/table-error.ps1) prints each new XLSX path and fails if a price or total changes.

1. Put Item and Price in A1:B1. Give Bread the formula `=1/0` and Milk the price 17. Sum B2:B3 in B4.
2. Run `Import-DnaTable $book A1:B3` and pipe the two objects to `Export-DnaTable $book D1`. Sum E2:E3 in E4. Write the first object's Price directly to G2 with `Set-DnaCell`.
3. Save, reopen and compare the types, values and totals. Repeat with two other errors, a working formula and literal text that spells the error's name.

| First price | Original total | Exported price | Exported total |
|---|---|---|---|
| `=1/0` | `#DIV/0!` | text `ExcelErrorDiv0` | 17 |
| `=NA()` | `#N/A` | text `ExcelErrorNA` | 17 |
| `=SQRT(-1)` | `#NUM!` | text `ExcelErrorNum` | 17 |
| `=4+5` | 26 | number 9 | 26 |
| literal `ExcelErrorDiv0` | 17 | text `ExcelErrorDiv0` | 17 |

**Expected:** an export of values can omit the formulas, but must keep their error values distinct from text. The [library contract](../../../docs/guide/libraries/README.md#what-to-know-in-every-language) says an error is a value that can be written to a cell. The imported object and G2 keep each original type and value. For the division case, the saved worksheet records G2 as an error and E2 as text. The matching `SUM` on the original prices gives the error.

## Where the types diverge

[`Export-DnaTable`](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L290-L302) turns enums into strings. [`DnaCalcError` is an enum](../../../crates/calc-hosting-ffi/dotnet/DnaCalc/Native.cs#L105-L119) with [its own error conversion](../../../crates/calc-hosting-ffi/dotnet/DnaCalc/Native.cs#L160-L169) if passed as a value. Check other table columns containing a mix of errors and ordinary text. The [two-sheet problem](split-table.md) is independent: no sheet switch or date here.

The same conversion also changes a typed empty cell into text. In a new workbook, `$one = Get-DnaCell $book B2` gives `DnaCalcEmpty`. Run `[pscustomobject]@{Item='Bread';Price=$one} | Export-DnaTable $book D1` and `Set-DnaCell $book G2 $one`. `COUNTA` on B2, E2 and G2 gives 0, **1**, 0 both immediately and on reopening, on both builds. This differs from [passing a null](table-blank.md), which stops the export.

Tested release 0.3.1 and isolated master `588c3093ff7ac2e9d9e432896da5049fc68d2192` on Linux x86-64, Rust 1.94.1, .NET SDK 10.0.405 and PowerShell 7.6.9, default module settings (en-US, automatic calculation). No random inputs, macros or external data. Reviewed `acc14436c`, `0e736e204` and `af2dd978a`, the tracker and earlier reports. No Windows run.
