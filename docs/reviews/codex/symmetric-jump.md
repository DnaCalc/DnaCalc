# A jump from −1 through 0 to 1 gets a slope of 165,140

**Open · 2026-12-29 · DNA Calc**

The gradient service treats a jump as a steep straight line. For `SIGN` and `IFS` it gives a program a slope of 165,140.3718518207 at zero. The equivalent nested `IF` warns that the slope at this point cannot be trusted. The cells themselves all show the right answers.

## Reproduce with A1 and B1

1. Set A1 to 0 and B1 to `=SIGN(A1)`. Ask `FastCalc::point` for B1 with A1 as a numeric input. Read `forward(&[1.])` and `backward(&[1.])`.
2. Repeat with `=IFS(A1<0,-1,A1>0,1,TRUE,0)` and then `=IF(A1<0,-1,IF(A1>0,1,0))`.
3. Enter A1 values on each side and compare the worksheet with the trials. Run the [case](cases/entry.rs) from DnaCalc with Bash, jq and the project toolchain:

```sh
bash docs/reviews/codex/cases/entry.sh symmetric_jump
```

| A1 | −0.125 | −0.0009765625 | 0 | 0.0009765625 | 0.125 |
|---|---:|---:|---:|---:|---:|
| All three formulas | −1 | −1 | 0 | 1 | 1 |

**Expected:** `Doubtful` naming B1 at zero. [The result type](../../../crates/calc-engine/src/data_table/gradients.rs#L42-L48) requires this when a formula jumps. [The contract](../../design/fast-calc/SPEC.md#5-what-each-kind-of-formula-allows) names `IFS` at a border explicitly. From zero the change per unit is 8 at the larger step and 1,024 at the smaller one. The quotient keeps increasing as the step shrinks.

**Actual:** `SIGN` and `IFS` give `By { slope: 165140.3718518207, from: Steps, warning: Some(Branch) }` in both directions. The nested `IF` gives `Doubtful` naming B1. All four nonzero points give zero slopes, and all 15 trial values match ordinary entry. Another control: put `=A1*10` in B1 and ask for `=SIGN(B1)` in C1 against A1. The five values stay the same but the slope becomes 1,651,403.718518207.

Reproduced on clean isolated master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux, default host settings, blank workbook. No random input or Excel comparison. No prior report found in the tracker or reviews.

## Why two sides can agree

The [step comparison](../../../crates/calc-engine/src/data_table/gradients.rs#L398-L419) accepts the first step when the left and right quotients agree. Here both are the reciprocal of that step, so it never checks a different size. The [numeric IF condition](numeric-condition.md) loses the distinction on the rules path instead. Check other three-way choices with equal jumps on either side of the middle value.
