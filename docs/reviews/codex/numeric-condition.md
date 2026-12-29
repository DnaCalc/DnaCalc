# A numeric IF condition hides a jump from the gradient service

**Open · 2026-12-29 · DNA Calc**

At zero, a result jumps from 4 to 12 for a move of any size in either direction. A program asking for its slope gets **7 from rules**. It gets the same branch warning as it does safely away from zero. Writing the condition as `A1<>0` instead of `A1` makes the service identify the jump.

## Two cells

1. Enter `0` in A1 and `=IF(A1,12,A1*7+4)` in B1.
2. Ask `FastCalc::point` for B1, with A1 a numeric input at zero. Read `forward(&[1.])` and `backward(&[1.])`.
3. Enter −0.125, −0.0009765625, 0, 0.0009765625 and 0.125 in A1. Repeat with `=IF(A1<>0,12,A1*7+4)`. Run the [case](cases/entry.rs) from DnaCalc with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/entry.sh numeric_condition
```

Both worksheets give 12, 12, 4, 12, 12. All ten trial values agree with ordinary entry. The slope is zero at all four nonzero inputs, for both formulas in both directions.

**Expected at zero:** `Doubtful` naming B1. The [IF contract](../../design/fast-calc/SPEC.md#5-what-each-kind-of-formula-allows) requires this exactly at the border. The [branch warning](../../design/fast-calc/SPEC.md#63-what-the-answer-says) covers a change further away. The expression with slope 7 only applies at the single point where A1 is zero.

**Actual at zero:** `By { slope: 7.0, from: Rules, warning: Some(Branch) }` both ways. The explicit comparison gives `Doubtful` naming B1 both ways.

Reproduced on clean isolated master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux, blank workbook, default host settings. No random input or Excel assumption. No previous report found in the tracker or reviews. Unlike the [rate multiplied by zero](rate-at-zero.md), this needs no intermediate cell and no loss of a warning on the way to another result.

The [numeric condition](../../../crates/calc-fml/src/eval/slopes.rs#L220-L229) selects the false branch and adds a warning when the condition moves. Only the [explicit comparison](../../../crates/calc-fml/src/eval/slopes.rs#L284-L289) checks for equality with different slopes. Check numeric expressions such as `IF(A1-1,12,4)` at one as well. The [existing boundary test](../../../crates/calc-host/tests/gradients.rs#L102-L121) uses an explicit comparison.
