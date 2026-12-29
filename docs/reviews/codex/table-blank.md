# One blank amount stops a PowerShell table export

**Open · 2026-12-29 · DNA Calc libraries**

Importing sales with an amount still to be filled in works. Piping those same rows back to the workbook stops the script, including the row whose amount is known. This is a visible refusal. The [price error](table-error.md) instead lets the export finish with a different value.

## Reproduce

Run from the repository root on Linux x86-64 with Rust, .NET 10 and PowerShell 7.6:

```sh
bash docs/reviews/codex/cases/powershell.sh table-blank
```

With [0.3.1](https://github.com/DnaCalc/DnaCalc/releases/tag/libraries-v0.3.1) installed, run `pwsh -NoProfile -File docs/reviews/codex/cases/table-blank.ps1` instead. The [case](cases/table-blank.ps1) uses only new workbooks.

1. Enter Item, Amount in A1:B1, Milk, 17 in A2:B2 and Bread, 29 in A3:B3. Leave B2 empty by using `Set-DnaCell $book B2 $null`.
2. Run `Import-DnaTable $book A1:B3 | Export-DnaTable $book D1`. Repeat with just B3 empty, then with both prices.
3. As a control, use `Set-DnaCell` on G1:H3 with a rectangular array holding the same rows, with an explicit `$null` for the missing amount.

**Expected:** two rows including one empty amount in the same position. The [module](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L265-L273) recognises an empty cell and produces a property comparing equal to `$null`. The [library accepts null as an empty cell](../../../crates/calc-hosting-ffi/dotnet/DnaCalc/Native.cs#L156-L161). The array preserves the types and both values in all three cases.

**Actual:** with both amounts the table copies correctly. With either amount absent, `set_Item` reports `A System.Management.Automation.PSObject is no value of Excel.` A single object with its Amount explicitly set to `$null` fails too, without importing anything.

## Where to look

The [exporter](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L292-L302) assigns the output of an `if` with no `else` when a property is null. In a separate PowerShell control, assigning an `if` that produced no output to the array slot left a PSObject where assigning `$null` directly worked. Check the [list conversion](../../../crates/calc-hosting-ffi/powershell/DnaCalc/DnaCalc.psm1#L19-L27) for the same distinction. A flat list containing `$null` also failed through `Set-DnaCell` and `Invoke-DnaFormula`.

Tested release 0.3.1 and clean isolated master `588c3093ff7ac2e9d9e432896da5049fc68d2192`, Linux x86-64, Rust 1.94.1, .NET SDK 10.0.405, PowerShell 7.6.9, default en-US and automatic calculation. No external data, macros or random inputs. Checked prior reports and the tracker. No Windows run.
