# Undo of an empty row changes the first two calculated amounts

**Open · 2026-12-29 · DNA Calc hosting API**

A program writes a counter and leaves calculation until later. Inserting empty row 10 and undoing that insertion changes the counter in A1 from **7 to 80** on the first calculation. The extra 73 is the previous formula's answer. A second calculation still includes it.

## One cell, one iteration

1. Open a blank workbook. Set Manual calculation, iteration on, maximum iterations 1 and maximum change 0.001.
2. In A1 use `SessionCommand::EnterCell` to enter `=23+50`. Check it shows 73. In the other case leave A1 empty.
3. In one `SessionCommand::Edit` set A1 to `=IFERROR(A1+7,100)`. This is the host's [batch edit](../../../crates/calc-host/src/session_command.rs#L52-L56). [The caller decides when to calculate it](../../../crates/calc-host/src/session.rs#L3896-L3910). The new formula has no result yet.
4. Insert row 10, then Undo. Call `Recalculate` twice. Compare with skipping both steps before calculation, and with inserting the row and leaving it in place.

| A1 before the edit | Neither step | Insert only | Insert and Undo |
|---|---|---|---|
| Empty | 7, 14 | 7, 14 | **100, 107** |
| Formula giving 73 | 7, 14 | 7, 14 | **80, 87** |

**Expected:** 7, then 14 in every column. [A newly entered formula starts at zero](../../../crates/calc-engine/src/recalc.rs#L1514-L1535), even when it replaces another formula. Row 10 is outside the formula and its only reference. Neither command calculates A1. The formula, calculation settings and pending display are the same at every check before Calculate. Both wrong numbers are new calculated results, not readings of the old display.

Ordinary `EnterCell` calculates the counter immediately and does not reproduce this. Calculating the batch before the insertion also prevents it. Undoing a value edit in D4 instead gives 7, 14. Redoing the insertion after Undo still gives the wrong pair. Without IFERROR the empty case gives `#VALUE!` twice. No Excel behaviour is inferred here.

## Reproduce

Run [undo_iteration](cases/entry.rs#L547-L605) from the repository root. It checks the settings and formula before calculation, then compares the calculated bits. The four controls pass and the final assertion fails for both Undo cases.

```sh
bash docs/reviews/codex/cases/entry.sh undo_iteration target/review-iteration
```

Verified on a fresh isolated build of `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux x86-64, Rust 1.94.1. No random inputs. Reviewed `e4e01c5a4`. The existing [uncached file test](../../../crates/calc-engine/tests/acceptance.rs#L4341-L4412) passes. There is no file to import in this example. dc-1nbp.15 concerns keeping **published** results on Undo. dc-obf25 concerns a displayed zero with iteration **off**. Neither checks this counter's first calculation. No equivalent prior report found.

**Hypothesis:** [restoring the prior revision](../../../crates/calc-host/src/command.rs#L1813-L1828) [carries results but loses the fact that the formula is newly entered](../../../crates/calc-engine/src/state.rs#L1958-L1987). That would let the old result seed the counter, or treat an empty cell as a file with no cached answer. Compare the [other rebuild path](../../../crates/calc-engine/src/state.rs#L2215-L2225), which carries both facts. Check Undo of sheet changes and table rebuilds as well.
