# Writing Formula2 back doubles three prices instead of one

**Open · 2026-12-30 · DNA Calc**

A macro runs `Range("D102").Formula2 = Range("D102").Formula2`. The price for two units jumps from **38 to 110** and stays there after reopening. With the same prices and a direct address in place of OFFSET, the macro keeps 38.

## Compare the same three cells by address and by OFFSET

Put 7, 19 and 29 in A101:A103. Use `Range.Formula` to enter the four formulas below, omitting the `@` signs. Read each through `Formula2`, write that string back to the same property, save an XLSM copy and reopen. Rebuild before each reading.

| Cell | What Formula2 returns before the write | Before | After | Reopened |
|---|---|---:|---:|---:|
| C102 | `=SUM(@A101:A103*2)` | 38 | 38 | 38 |
| D102 | `=SUM(OFFSET(A101,0,0,3,1)*2)` | 38 | **110** | **110** |
| E102 | `=@TYPE(OFFSET(A101,0,0,3,1))` | 1 | **64** | **64** |
| E3 | `=@TYPE(OFFSET(A101,0,0,3,1))` | 16 | **64** | **64** |

**Expected:** [re-entering the displayed formula](../../design/workbook-fuzzer.md#L47) should leave the value alone. Row 102 used 19 × 2. D102 now gives (7 + 19 + 29) × 2. TYPE distinguishes a number (1) or an error outside those rows (16) from the whole array (64). Putting `@` immediately before OFFSET instead of outside TYPE or leaving it out keeps all four original answers. So does skipping the writes. Writing just one cell changes only that cell, and C102 never changes.

The [Excel 16.0.20527 measurements](../../../crates/calc-fml/src/eval/legacy.rs#L86-L96) put `@` **inside** TYPE before this OFFSET. The [recording for INDIRECT on a spill](../../../crates/calc-host/tests/fixtures/engine/ms-typehash-indirect/excel.json#L8-L10) also puts it inside. Replacing OFFSET with `INDIRECT("A101:A103")` in the comparison above gave the same three changes. No live Excel run or claim about Excel's exact text for D102.

## Run the comparison

```sh
bash docs/reviews/codex/cases/macros.sh offset-price target/offset-price
```

The [case](cases/offset-price.txt) fails once per VBA engine, interpreter and JIT, on clean isolated DNA Calc `c5ae92db9d107392081215c8ee7e35312d30ba49`, Linux x86-64, Rust 1.94.1, en-US, automatic calculation, synthetic inputs, no seed. To inspect the copy, set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED=prices.xlsm`. In `xl/worksheets/sheet1.xml` D102 changes from an ordinary formula with 38 to an array formula with 110. C102 stores `_xlfn.SINGLE(A101:A103)` inside SUM. E3 and E102 store `_xlfn.SINGLE` around TYPE, too late to select one price.

TRANSPOSE needs no multiplication to show the change. Put 13, 23 and 37 in D4:D6 and also in D4:F4. Use Formula for `=SUM(TRANSPOSE(OFFSET(D4,0,0,3,1)))` in J5 and `=SUM(TRANSPOSE(OFFSET(D4,0,0,1,3)))` in E9. On both VBA engines, writing Formula2 back to itself changed **23 to 73** in both cells, including after reopening the XLSM. Controls in K5 and E10 entered through Formula2 with `@` just before OFFSET kept 23. This isolates the change on re-entry without deciding which value Excel would give the ordinary formula.

**Hypothesis:** [the display calculation](../../../crates/calc-fml/src/eval/legacy.rs#L557-L571) checks OFFSET's dimensions only in its other mode. [Under SUM](../../../crates/calc-fml/src/eval/legacy.rs#L109-L114) and [at TYPE](../../../crates/calc-fml/src/eval/legacy.rs#L530-L538) the distinction between a reference and an array [decides whether to insert `@`](../../../crates/calc-fml/src/eval/legacy.rs#L338-L346). Unlike [INDEX with a cell selector](index-total.md), where a direct [Formula2 read](../../../crates/calc-host/src/automation/formula.rs#L754-L777) refuses translation, this read succeeds and the [write](../../../crates/calc-host/src/automation/formula.rs#L542-L548) uses its answer. The [VSTACK case](type-ordinary.md) has an extra outer `@` but no reference to select and no change to 64. No earlier report of this OFFSET write found in either tracker or the reviews.
