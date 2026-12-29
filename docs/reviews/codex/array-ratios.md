# An edit makes two ratios and their total unavailable

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` the two rows give 5 and 4 after the edit and after Redo. E1 now follows 5, 9, 5, 9. The separate divisions agree throughout.

## Original failure

Changing a numerator from 0 to 20 makes a two-row legacy array lose **both answers**. DNA Calc calls the formula circular, even though each row divides by the previous row's result. The first row does not use the changed number. A sum of the two results also stops calculating.

## Reproduce

Run the [case](cases/array-ratios.json) from the repository root:

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values \
    docs/reviews/codex/cases/array-ratios.json --count 0 --out target/array-ratios.txt
cat target/array-ratios.txt
```

Put 2 in B1, 10 in A2 and 0 in A3. Enter `=IFERROR(ROUND(A2:A3/B1:B2,0),0)` across **B2:B3 with Ctrl+Shift+Enter**. In E1 sum B2:B3. D2 and D3 do the same divisions separately. Change A3 to 20.

| State | B2, B3 | D2, D3 | E1 |
|---|---|---|---|
| Initially and after Undo | 5, 0 | 5, 0 | 5 |
| After editing and after Redo | Both refused as circular (`dc-y2o`) | 5, 4 | `MissingInput` at B2 |
| Expected after editing | 5, 4 | 5, 4 | 9 |

The output lists changes only. Neither full calculation nor rebuilding restores the answers. Manual calculation has the same failure after Calculate. The workbook checker raises no alarm (160 comparisons, 7 left out).

## Why this is a false circle

B2 divides 10 by 2. B3 then divides 20 by 5. The quotients are exact integers, so neither rounding nor the fallback should change either one. **Changing only the unused fallback from 0 to 1 restores both results.** So does removing ROUND, removing IFERROR, or giving the array a separate column containing the same divisors.

The [project rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L58) and closed dc-b9qcr distinguish a chain from a cell that needs itself. In the [recording](../../../crates/calc-host/tests/fixtures/engine/array-own-cells/excel.json), sheet Error, Excel 16.0.20729.20116 calculates a previous-row division inside IFERROR cell by cell. [Microsoft describes this as CSE breakup](https://support.microsoft.com/en-us/office/dynamic-array-formulas-vs-legacy-cse-array-formulas-ca421f1b-fbb2-4c99-9924-df571bd4f1b4) and warns of possible inconsistencies. I did not run this exact formula in Excel. The defect here is the contradiction with DNA Calc's rule and controls.

The refusal also occurs with only B1 set to 2 and `=IFERROR(ROUND(10/B1:B2,0),0)` in B2:B3, with no edits or readers. Both versions reproduced on opening separate XlsxWriter files with legacy array records. The refusal applies to the calculated values, not file caches. Tested on a clean isolated build of master `96f49e65d2970fbb3057bd5bbf91e5ff635dfc2e`, Linux x86-64, Rust 1.94.1, automatic calculation, iteration off, no random inputs. Reviewed `f54b7d107`. Neither tracker nor previous reviews listed this example. The actual cycles in dc-y2o and the outstanding manual history cases in dc-v3ikr.55 are distinct.

**Hypothesis:** `crates/calc-engine/src/recalc.rs:9059–9071,9742–9782` tries an error and two large divisors before B2 is known. All three give 0 for B3: IFERROR replaces the error, and ROUND makes both small quotients zero. When the real divisor gives 4, the consistency check at lines 9825–9828 can return the circular refusal from lines 7722–7727. Check other previous-row arrays that map several possible inputs to the same result, including capped amounts and threshold tests.
