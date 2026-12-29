# A cut puts two sheet names on a single reference

**Open · 2026-12-29 · DNA Calc**

Cutting a formula from Sheet1 to Rates loses a calculated **62**. DNA Calc accepts the cut, then says the name's formula cannot compile. It saves the broken definition in the XLSX. Undo restores 62. Redo and reopening bring the failure back.

## Reproduce

Run the [case](cases/entry.rs) from the DnaCalc root on Linux:

```sh
bash docs/reviews/codex/cases/entry.sh cut_qualifier
```

1. Put 13 in Sheet1!A1 and 31 in Rates!A1. Define two names scoped to Sheet1: `Rates` refers to `=Sheet1!$A$1`, and `TotalCost` refers to `=Rates!$A$1*2`.
2. Enter `=TotalCost` in Sheet1!B2. It gives 62. Cut that cell to Rates!B2. Read the destination's definition of TotalCost and the calculated value.
3. Undo, Redo, save as XLSX, reopen and rebuild. Repeat from scratch with only the unused name changed to `Unused`.

| Name on Sheet1 | Stored TotalCost on Rates | After cut, Redo and reopening |
|---|---|---|
| Unused | `Rates!$A$1*2` | 62 every time |
| Rates | `Sheet1!Rates!$A$1*2` | Refused every time (`dc-b1l`) |

**Expected:** both give 62. The exclamation mark in `Rates!$A$1` already specifies a worksheet. Its cell and absolute address have not moved. Changing an unused name cannot turn that address into a reference to Sheet1. The [rule for a cut](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L88) keeps the copied definition's dependencies. The [recorded nested-name case](../../../crates/calc-host/tests/fixtures/engine/cutnested-qualified/excel.json) does not have this collision. No Excel answer is assumed for it.

## What changed

Reproduced on a clean isolated build of `8404e287515833b4d410d62b2ec9939b819c10b4`, Linux x86-64, Rust 1.94.1, automatic calculation, default host settings, no random inputs. Checked both definitions in `xl/workbook.xml`. Cutting to a third sheet instead gave the same wrong definition. That three-sheet case gave 62 throughout on `b151143490d14831d2e46472727921456e0eb82c`. Quoting Rates did not prevent the failure on current master. With `=Rates*2` instead, the local name really is needed and the new code correctly keeps 26.

[7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) introduced [the qualification step](../../../crates/calc-host/src/copy.rs#L1726-L1768). It checks for `!` **before** each matching identifier, even when `!` follows it. A local name `SUM` with `=SUM(Rates!$A$1,7)` also changed the function call to `Sheet1!SUM(Rates!$A$1,7)` and lost 38. LET and LAMBDA variables kept their values. The tracker, earlier reviews, dc-gf0 and the [answered question](excel-questions/cut-nested.md) cover choosing which names come along. I found no prior report of adding a qualifier to a worksheet name.
