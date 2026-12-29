# Copying a total into an excluded row gives zero

**Open · 2026-12-29 · DNA Calc**

In automatic calculation, copying a total from B4 into B3 leaves **11 in B4 and 0 in B3**, both marked calculated. The formulas are identical. Their criteria exclude row 3. A reader of the new total gives 1 instead of 12. Calculate restores both answers without an edit. Redo brings the wrong answers back.

## Reproduce

Run the [case](cases/sumif-copy.json) from the repository root:

```sh
cargo run --locked -p workbook-cases --bin workbook-fuzz -- values \
    docs/reviews/codex/cases/sumif-copy.json --count 0 --out target/sumif-copy.txt
cat target/sumif-copy.txt
```

Put 1, 2 and 3 in A1:A3, and 4 and 7 in B1:B2. In B4 enter `=SUM(SUMIF($A$1:$A$3,{1,2},$B$1:$B$3))`. In G1 enter `=B3+1`. Copy B4 to B3. The output lists only changes. B4 stays 11 throughout.

| Step | B3 | G1 | Expected B3, G1 |
|---|---:|---:|---|
| 0. Before copy | blank | 1 | blank, 1 |
| 1. Copy | 0 | 1 | 11, 12 |
| 2. Calculate | 11 | 12 | 11, 12 |
| 3. Undo | blank | 1 | blank, 1 |
| 4. Redo | 0 | 1 | 11, 12 |
| 5. Calculate Full | 11 | 12 | 11, 12 |

## Neither criterion uses B3

Only A1 matches 1, and only A2 matches 2. Adding two separate SUMIF calls with the same ranges gives 11 immediately, including on Redo. So does ending both ranges at row 2. Removing the outer SUM exposes the same failure: a lone 0 instead of 4 and 7 in B3:C3 until Calculate. Entering the formula in B3 through `EnterCell` also gives 0. Legacy `Range.Formula` entry of the combined total gives 11. In manual mode the pasted value is marked stale and Calculate gives 11 and 12.

The [project rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L59) applies the exclusion separately to each criterion. In the [recorded case](../../../crates/calc-host/tests/fixtures/engine/own-cell-left-out/excel.json), sheet Two, Excel 16.0.20729.20116 returns 6 and 0 for two text criteria in B3:B4 even though the sum range includes B3. That recording starts with the formula in place. It does not test this copy. The contradiction here is between DNA Calc's own calculations with unchanged inputs.

Verified on a clean isolated build of `8016095dca9fe453cd4879b6bb561fa5f591d0e1`, Linux x86-64, Rust 1.94.1, automatic, iteration off, en-US, no random inputs. The checker gave no alert (126 comparisons, 23 left out). I found no prior report of this entry or copy case in the tracker or reviews. Reviewed `5c50db974`, `f54b7d107` and `c7ba27123`.

**Hypothesis:** `crates/calc-func/src/catalogue/conditional.rs:987–1019` tries the whole target before narrowing the read to selected rows. On entry, `crates/calc-engine/src/read.rs:2145–2162,2724–2749` can record a read of the formula's own cell even in this first attempt. `crates/calc-engine/src/recalc.rs:10035–10045,10718–10731` distinguishes a new entry from an established spill and can make the formula wait on itself. Check other array criteria, including SUMIFS and a range of criteria, both at entry and after a subsequent calculation.
