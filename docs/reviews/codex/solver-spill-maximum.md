# Solver calls zero the maximum when the sheet already shows four

**With one changing cell and just three possible values, DNA Calc's Solver reports `Solved` at the worst of the three.** It can also say that a reachable target is impossible. The worksheet calculates correctly. Solver returns a proposed answer and leaves the sheet alone.

## Leaving a zero out of SUM changes Solver's answer

Enter `2` in A1, `=SEQUENCE(A1+1,1,0,2)` in B1 and `=SUM(B2:B3)-A1` in C1. Ask the linear Solver to maximize C1 by changing A1 to a whole number from 0 through 2. It returns A1 = 0, C1 = 0. These are all the possibilities, checked by typing each input:

| A1 | B1 | B2 | B3 | C1 |
|---:|---:|---:|---:|---:|
| 0 | 0 | blank | blank | 0 |
| 1 | 0 | 2 | blank | 1 |
| 2 | 0 | 2 | 4 | **4** |

The score rises by 1, then by 3. The [linear Solver](../../design/fast-calc/SOLVER.md#5-the-parts) should report `NotLinear(C1)`. Change just the start of the sum to B1, which always holds zero. All three scores stay the same and Solver now gives that refusal. `=SUM(B1#)-A1` also gives the refusal.

## The test for a straight line misses cells that a spill can reach later

[Solver asks for slopes at zero](../../../crates/calc-host/src/solver.rs#L348-L366), regardless of the starting value in the worksheet. At zero, SEQUENCE occupies only B1. To find [which cells can change the sum](../../../crates/calc-engine/src/data_table/gradients.rs#L310-L330), the engine checks [inputs, formulas and cells that arrays currently fill](../../../crates/calc-engine/src/data_table/gradients.rs#L389-L401). It finds nothing in B2:B3. Only the subtraction of A1 remains. Solver gets a slope of −1 without a warning, even though each step up in A1 increases the score.

[The new check for each result](../../../crates/calc-engine/src/data_table/gradients.rs#L217-L230) follows the recorded slopes back from C1. It misses [the nonlinear B1](../../../crates/calc-engine/src/data_table/gradients.rs#L253-L271) unless B1 is included in the sum. The engine already tracks [where an array could grow](../../../crates/calc-engine/src/data_table.rs#L110-L122) when working out which formulas to calculate. That possibility matters here too. [Checking the proposed point](../../../crates/calc-solver/src/linear.rs#L36-L42) confirms that zero is allowed. It cannot show that [there is no better point](../../../crates/calc-host/src/solver.rs#L97-L113).

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh solver_spill_maximum target/solver-spill-review
```

The [case](cases/entry.rs#L2671-L2710) tests the workbook host on Linux x86-64. On clean `ddf70ff07` Solver refused both sums. On clean isolated builds of `0b626d28a9f90b887790fd75b02871432ce24837` and `4505ac9e85888cb31b2a818a2c7eaca0f65ad457` only the sum starting at B2 failed the final assertion. That establishes a regression between builds without isolating one commit. No live Excel or browser. DNA Calc's [Solver window is not built](../../design/fast-calc/SOLVER.md#the-solver).

In 128 more workbooks on `0b626d28a` I used SEQUENCE or FILTER, rows or columns, upper limits of 2 or 4 and the set-up stored in worksheet names. I tested each allowed input, Undo, Redo and reopening with a rebuild. Of 1,024 Solver calls:

- With the first cell outside the sum, Solver reported zero as best 64 times when maximizing the score and 64 times when minimizing its negative. Another 128 calls reported `Infeasible` for a target of 4 or a constraint that the score be at least 4. A1 = 2 meets both.
- Including the first cell or using the spill reference gave 512 correct refusals. All 256 linear controls gave the right solutions.

Of 512 input points, the only 32 wrong linearity decisions were at zero with the first cell excluded. Asking for the score alone or beside a linear result made no difference. I checked 3,520 Solver names and 1,408 cell values in 256 XLSX files. In 64 pairs the only difference across all unpacked parts was the start of the SUM range.
