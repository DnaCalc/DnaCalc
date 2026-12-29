# The formula checker rejects a result that matches Excel

**Open · 2026-12-29 · review tooling**

The workbook fuzzer says that `IFERROR(C2,42)` should give `#NUM!` when it reads a particular rounding overflow. DNA Calc gives the same number as the recorded full Excel calculation, down to the last bit. The warning also fires when the formula simply copies C2.

## Reproduce

From the DnaCalc root, with Rust, Bash and jq, run the [two-cell case](cases/display-twin.sh):

```sh
bash docs/reviews/codex/cases/display-twin.sh explained
```

Keep only C2 and D3 from [the recorded workbook](../../../crates/calc-host/tests/fixtures/engine/ms-dbedit-fullfirst/scenario.json#L25-L29). Build the sheet from formulas and run a full calculation. The script prints the Excel reading, then the calculated cells and the `explained` verdicts. It exits 1. The warnings already appear in the newly built sheet. Neither value changes on full calculation.

| C2 | D3 | Calculated D3 | Checker |
|---|---|---|---|
| `=ROUND(7E+307*2,-308)` | `=IFERROR(C2,42)` | `n:7fe1ccf385ebc8a0` | Agrees |
| `=10^309` | `=IFERROR(C2,42)` | 42 | Agrees |
| `=ROUND(8E+307*2,-308)` | `=IFERROR(C2,42)` | `n:7ff1ccf385ebc8a0` | `Number(NaN), not Error(2036)` |
| Same | `=C2` | `n:7ff1ccf385ebc8a0` | `Number(NaN), not Number(NaN)` |

**Expected:** accept the calculated copy or [leave the comparison out when uncertain](../../design/workbook-fuzzer.md#what-is-checked). In the [Excel 16.0.20729.20116 recording](../../../crates/calc-host/tests/fixtures/engine/ms-dbedit-fullfirst/excel.json#L3-L10), step 1 (`calculate-full`) gives `n:7ff1ccf385ebc8a0` for both C2 and D3 with IFERROR. Step 0 is different: the file opens in Excel with `e:2036` in both cells. Those two opening differences were the only mismatches in 57 formula readings when I replayed the full scenario. The reduced case never opens that file.

## Why a direct reference matters

DNA Calc [preserves the special rounding result on copying](../../../crates/calc-value/src/value.rs#L930-L945). The checker [decodes its bits as a number](../../../tools/workbook-cases/src/fuzz/explain.rs#L389-L401). Its [IFERROR rule](../../../tools/workbook-cases/src/fuzz/explain.rs#L1143-L1157) passes that number on, but [the enclosing call](../../../tools/workbook-cases/src/fuzz/explain.rs#L768-L772) turns any nonfinite scalar number into `#NUM!`. A direct reference bypasses that conversion. The [number comparison](../../../tools/workbook-cases/src/fuzz/explain.rs#L1461-L1469) still subtracts the two values, which cannot establish equality for these bits. Check other functions that pass values through, including IF and IFNA. Identical bits alone do not qualify an arbitrary number as this rounding result.

Reproduced on clean isolated `0534775bedf796b5afb47e639b531693aaef93b3`, Linux x86-64, Rust 1.94.1, default settings, no generated inputs. The full `ms-dbedit-fullfirst`, `-cached`, `-sameinput` and `-samekey` cases all flag D3. This comparison uses no [second display workbook](display-twin.md) and is separate from the [saved-value differences](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#what-dcount-sees-after-clearing-a-record-growing-a-spill-or-reopening-a-book).
