# One PowerShell table operation uses two worksheets

**Open · 2026-12-29 · DNA Calc libraries**

An import returns Bread with an amount of 7 February 2026. No sheet contains that row. Exporting a replacement customer record to the active sheet overwrites the bread sale on the other sheet and changes its total from 29 to 46,060. The export reports success. Both sheets keep the changes after saving and reopening.

## Reproduce

Run from the repository root on Linux x86-64 with Rust, .NET 10 and PowerShell 7.6:

```sh
bash docs/reviews/codex/cases/powershell.sh split-table
```

The [case](cases/split-table.ps1) also runs directly with the installed [0.3.1 module](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.3.1): `pwsh -NoProfile -File docs/reviews/codex/cases/split-table.ps1`. It writes a new XLSX, prints its path and fails if the sheets were mixed.

1. Give Sheet1 a table in A1:B2 with Item, Amount and Bread, 29. Give D1 `=SUM(B2)`. Add Sales with Client, Due and Bob, 7 February 2026 in the same range.
2. Activate Sheet1 and import `A1:B2`. It gives Bread, 29. Activate Sales and import `Sales!A1:B2`. It gives Bob and his date. Import `A1:B2` now. **Actual:** Item = Bread, Amount = Bob's date. `Get-DnaCell B2` reads 29 while `Application.Range("B2").Value2` reads 46060.
3. Set Sales B2 to General and 85. Export one object, Client = Ana and Due = 7 February 2026, to `A1`. Save and reopen. Read both sheets with explicit names.

| Sheet | Expected after export to Sales | Actual after reopening |
|---|---|---|
| Sheet1 | Bread, 29. Total 29. | Ana, 46060 as a number. Total 46060. |
| Sales | Ana, 7 February 2026 | Bob, 25 March 1900 (the unchanged 85 now formatted as a date) |

The [library guide](../../../docs/guide/libraries/powershell.md#tables-of-objects) describes one object per row. Even if a bare address were taken to mean Sheet1, one input range must supply both the price and the item. One export must put the value and its format together. The worksheet XML confirms Sheet1 B2 is 46060 with no date style and D1 still sums B2. Sales B2 holds 85 with a style for `yyyy-mm-dd hh:mm:ss`. Reopening before the import instead brought both readers to Sales.

## Where the sheets diverge

[Import-DnaTable](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L262-L274) takes the headings and regular values from the workbook indexer but substitutes any dates from `Application.Range`. [Export-DnaTable](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L300-L306) writes the block with the indexer and formats it with `Application.Range`. [The library](../../../crates/calc-hosting-ffi/src/lib.rs#L305-L317) resolves bare addresses from the [loaded active tab](../../../crates/calc-doc/src/load/mod.rs#L1800-L1804); [the object model](../../../crates/calc-host/src/automation.rs#L1404-L1423) consults the live selection. Check mixed use of these APIs in other language bindings too. The [driver's apostrophe problem](drive-sheet.md) needs no change of active tab and has a different cause.

Tested the 0.3.1 release and the source of master `588c3093ff7ac2e9d9e432896da5049fc68d2192`, Linux x86-64, Rust 1.94.1, .NET SDK 10.0.405, PowerShell 7.6.9, default module settings (en-US, automatic calculation). No macros, external data or random inputs. Reviewed the library release and examples in `acc14436c`, `0e736e204` and `af2dd978a`. Checked the tracker and previous reviews. No Windows run.
