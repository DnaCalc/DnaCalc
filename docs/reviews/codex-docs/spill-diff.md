# A 100% match from dnacalc diff can hide a stale amount in a sorted list

**High — a script checking saved values can approve a wrong result.** Linux CLI v0.3.0 (`f1f21a8a`), guide at `588c3093`. The issue is the scope of the recommended check. SORT itself calculated correctly.

1. Unpack the Linux CLI, put its directory on PATH and copy [later.xlsx](cases/spill/later.xlsx) and [first.xlsx](cases/spill/first.xlsx) into a fresh folder.
2. Follow section 6 of `docs/guide/LINUX.md`. Run `dnacalc diff later.xlsx --json`, then `echo $?`. Also try `dnacalc diff later.xlsx --cells --json`.
3. Run `dnacalc get later.xlsx C1 C2 C3 --json`. Compare the cached and calculated numbers for C2.
4. Run `dnacalc recalc later.xlsx --out updated.xlsx`, then `dnacalc get updated.xlsx C2 --json`.
5. For comparison run `dnacalc diff first.xlsx --json` and check its exit status.

**Observed** — Step 2 exits 0 with pass_rate 1.0, one match and no mismatches. Even with `--cells` only C1 appears. Step 3 shows **1000 cached and 240 calculated** in C2. Recalculation saves 240 there. The control, where C1 changes from 100 to 90, exits 1 and names the mismatch.

**Why these files differ** — [The generator](cases/spill/spill-check.py) uses the 0.3.1 Python wheel to save [three amounts](cases/spill/original.xlsx) with `=SORT(A1:A3)` in C1. It then changes a single input in each copy without refreshing the results, as can happen when another script writes a workbook. In later.xlsx A2 changes from 1000 to 240. In first.xlsx A1 changes from 100 to 90. Both copies retain all three original saved results.

**Expected** — The guide recommends diff to see whether DNA Calc agrees with the stored values. The command's narrower description in `--help`, “every formula cell”, could mean only the cell containing the formula. Readers should be told explicitly that a successful check can miss all results below or beside it. To verify a spilled table they need to compare the cached and calculated values for the entire output, including cells without their own formula.

**Reproduction** — 2/2 fresh directories with independently generated input sets and new CLI processes. Both controls failed the check as intended.

**Additional check** — The CLI built from `588c3093` also passed later.xlsx and showed 1000 versus 240 in C2 with get in 2/2 fresh folders.
