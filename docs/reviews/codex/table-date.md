# A PowerShell table copy moves a due date forward 1,462 days

**Open · 2026-12-29 · DNA Calc libraries**

In a workbook that counts dates from 1904, copying a row with `Import-DnaTable` and `Export-DnaTable` turns **7 February 2026 into 8 February 2030**. A worksheet formula subtracting the two dates gives 1,462 days. The wrong date survives saving and reopening. This needs only one worksheet.

## Reproduce

From the repository root on Linux x86-64 with Rust, .NET 10 and PowerShell 7.6:

```sh
bash docs/reviews/codex/cases/powershell.sh table-date
```

With the [0.3.1 module](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.3.1) installed, run `pwsh -NoProfile -File docs/reviews/codex/cases/table-date.ps1`. The [case](cases/table-date.ps1) prints each new XLSX path and fails on a changed date.

1. Start a workbook, set `Date1904` before writing anything, put Due in A1 and `=DATE(2026,2,7)+0.5` in A2. Format A2 as a date and time.
2. Import A1:A2. The object's Due property is noon on 7 February 2026. Export that object beside the original, starting in B1. Write the same property with `Set-DnaCell` to C2 and with `Range.Value` to D2. Put `=B2-A2` in E2.
3. Save, reopen, read the numbers and import B1:B2. Repeat with the other calendar.

| Calendar | Original A2 | Export B2 | Set-DnaCell C2 | Range.Value D2 | Days apart E2 |
|---|---:|---:|---:|---:|---:|
| 1900 | 46060.5 | 46060.5 | 46060.5 | 46060.5 | 0 |
| 1904 | 44598.5 | **46060.5** | **46060.5** | 44598.5 | **1462** |

**Expected:** the copy in the same workbook keeps the date and time, so E2 is zero. Both the original formula and `Range.Value` independently give 44598.5 in the second file. Import of the exported row gives noon on 8 February 2030. The [existing regression test](../../../crates/calc-host/tests/automation.rs#L26181-L26206) for dc-dibvx checks the inverse on read and write through `Range.Value`. That route works here too.

## Where the date becomes a number

[The module](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L295-L305) sends the date through the [.NET workbook indexer](../../../crates/calc-hosting-ffi/dotnet/DnaCalc/Workbooks.cs#L33-L40). [Packing](../../../crates/calc-hosting-ffi/dotnet/DnaCalc/Native.cs#L169) tags a DateTime as a date with its OLE value. [The workbook setter](../../../crates/calc-hosting-ffi/src/lib.rs#L610-L625) uses [the same number for a date and a raw double](../../../crates/calc-ffi-functions/src/value.rs#L251-L260) before the workbook sees the cells. [Range.Value](../../../crates/calc-host/src/automation/mutation.rs#L1626-L1637) adjusts only dates. Check other callers of `dna_set` that supply typed dates. Plain numeric serials must remain unchanged.

Tested release 0.3.1 and isolated master `588c3093ff7ac2e9d9e432896da5049fc68d2192` on Linux x86-64, Rust 1.94.1, .NET SDK 10.0.405 and PowerShell 7.6.9, default module settings (en-US, automatic calculation). No random inputs, macros or external data. Reviewed `acc14436c`, `0e736e204` and `af2dd978a`, the tracker and earlier reports. No Windows run.
