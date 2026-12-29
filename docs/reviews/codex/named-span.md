# COUNT gives zero for a named range across sheets

**Repaired in [7b845bb04](https://github.com/DnaCalc/DnaCalc/commit/7b845bb04f371de796e6b7da8dcb590050d599cc) · 2026-12-29 · DNA Calc**

On clean master `8404e2875` both forms counted four numbers and two sheets. Both sums changed from 26 to 34. See also the [answer about parentheses and aliases](excel-questions/span-wrappers.md).

## Original failure

Four numbers on two worksheets count as **zero** when the formula refers to them by a workbook name. The same reference written directly gives four. SUM and SHEETS give `#REF!` through the name. Calculation, a full rebuild and reopening do not resolve the difference.

## Reproduce

Run the [three-sheet case](cases/named-span.json) from the repository root:

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values \
    docs/reviews/codex/cases/named-span.json --count 0 --out target/named-span.txt
grep 'Grid!' target/named-span.txt
```

Use sheets Grid, North, South in that order. Put 3 and 5 in North!B2:B3, and 7 and 11 in South!B2:B3. Define `Pair` as `=North:South!$B$2:$B$3` and `First` as `=North:South!$B$2`. On Grid compare:

| Function | A: `Pair` | B: `North:South!$B$2:$B$3` | C: `First` |
|---|---:|---:|---:|
| COUNT | 0 | 4 | 2 |
| SUM | #REF! | 26 | 10 |
| SHEETS | #REF! | 2 | 2 |

**Expected:** A and B agree. Set South!B3 to 19. Only the direct sum changes, to 34. The output records changes only. Zero is `n:0000000000000000`, four is `n:4010000000000000` and `#REF!` is `e:2023`. These are calculated results, not imported caches or refusals.

[Microsoft describes naming a 3-D range](https://support.microsoft.com/en-us/office/create-a-reference-to-the-same-cell-range-on-multiple-worksheets-c906f8b4-c648-4aa0-8063-65d38d03370f) and [counting its sheets](https://support.microsoft.com/en-us/excel/functions/sheets-function). The [project rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#where-the-differences-stand) says a name used as an argument stands for the range itself. Excel's [named single-cell span](../../../crates/calc-host/tests/fixtures/engine/creator-span-named/excel.json) and [direct two-row sum](../../../crates/calc-host/tests/fixtures/engine/creator-span-rows-first/excel.json) cover the controls, not this exact combination.

## What distinguishes the failure

Reproduced on clean master `ef08af54e472b324117977868247f61128ba1b00`, Linux x86-64, Rust 1.94.1, automatic calculation, default options, no random inputs. The ordinary `workbook-fuzz check` made 227 comparisons, one left out, with no alarm. An XLSX made separately with XlsxWriter, with empty formula caches and the definitions checked in `xl/workbook.xml`, gave the same nine results through `workbook-fuzz books`.

* With the very same name, `=North!$B$2:$B$3` works, changing it to the two-sheet range fails, Undo works and Redo fails. Changing it to `=North:South!$B$2` works.
* A horizontal pair fails too. Even `=North:South!$B$2:$B$2` gives zero through the name while `=North:South!$B$2` counts two. The second endpoint matters even when it adds no cells.

**Hypothesis:** `named_span` in `crates/calc-fml/src/eval/compile.rs:2538–2571` accepts only a `SheetSpan3DReferenceExpr` at the root. `parse_formula` reports that root for the single address, but `RangeExpr` with a sheet span on the left for both two-endpoint spellings. Direct arguments use already bound references at lines 2586–2595. Check other functions that accept ranges across sheets.

Reviewed `31a3d7e4d`, earlier reviews and the tracker. The cell-like sheet names in dc-0qa7k, moving endpoints in dc-6u6r3 and legacy array placement in dc-wlv2t are absent here.
