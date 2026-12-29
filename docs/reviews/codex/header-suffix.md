# A macro cannot rename a heading when its old name is the next free one

**Open · 2026-12-29 · DNA Calc**

A price table has `Price2` on the left and `Price` on the right. Entering the text `Price` in the left heading succeeds through `Formula`. Assigning the same text to `Value2` stops the macro with a duplicate-name refusal. This is a visible refusal, not silent damage to amounts.

## Reproduce

Run the [three cases](cases/header-suffix.txt) from DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh header-suffix
```

Create table Fees at B1:C2, with amounts 7 and 23. Put a `SUM` of each named column in E1 and E2. Set B1 to the plain text `Price`. Read both headings and both sums.

| Starting headings | Member used | Result on both interpreter and JIT requests |
|---|---|---|
| Price2, Price | Formula | Price, Price2; sums 7 and 23 |
| Amount, Price | Value2 | Price, Price2; sums 7 and 23 |
| Price2, Price | Value2 | Refused: “Use a nonempty, unique column name of at most 255 UTF-16 units (dc-971p); nothing changed” |

**Expected:** the third case should also finish with `Price/Price2/7/23`. The [shared rule](../../../crates/calc-doc-model/src/table_names.rs#L61-L84) gives the right column the smallest free suffix starting at 2, excluding the name being replaced. Both calls supply plain text, with no formula to interpret. The [recorded neighbouring case](../../../crates/calc-host/tests/fixtures/engine/creator-header-suffix/scenario.json) has a *third* column keeping the suffix, unlike this one. The expectation here is agreement within DNA Calc. No live Excel run.

Clean isolated master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, en-US, automatic calculation, ordinary macro workbook in memory. A second comparison with `Tax2` and `Tax` also failed through `Value` and `Value2`, but worked through `Formula` and `Formula2`.

## Where to look

The [macro's value write](../../../crates/calc-host/src/automation/mutation.rs#L708-L732) asks the shared rule for the right column's new name, then dispatches that rename first. `Price2` is still on the left, so the [uniqueness check](../../../crates/calc-host/src/tables.rs#L1917-L1934) refuses the first step. The [ordinary entry path](../../../crates/calc-host/src/tables.rs#L2681-L2703) handles an exchange by using temporary free names. Check case-only variations and longer occupied suffix sequences as well. This single-cell failure in `0a6884cb4` is independent of [cells omitted around a header](header-write.md).
