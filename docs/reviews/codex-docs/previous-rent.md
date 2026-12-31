# Saving February's bill with --out leaves January's 1,000 in the file

**High for scripts that read saved results.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. In a fresh folder with the released CLI on PATH put [Jan.xlsx](cases/rent-month/Jan.xlsx). D2 extracts the month from the first three letters of the filename with CELL and MID. E2 sums that month's rent from A2:B3.
2. Run `dnacalc diff Jan.xlsx`. Both results match. Follow sections 2 and 6 of `docs/guide/LINUX.md` to update February's amount and save a new file. Run `dnacalc set Jan.xlsx B3 1400 --out Feb.xlsx --json`.
3. Run `dnacalc get Feb.xlsx B3 D2 E2 --json` and compare the cached and calculated values. Run `dnacalc diff Feb.xlsx`.
4. Without changing a cell, run `dnacalc recalc Jan.xlsx --out Feb-copy.xlsx --json`. Repeat the checks on Feb-copy.xlsx.
5. Run `dnacalc recalc Feb.xlsx --out Feb.xlsx` and then `dnacalc diff Feb.xlsx`.

| Output before step 5 | February rent in B3 | Saved month and bill | Recalculated on opening |
|---|---:|---|---|
| [Feb.xlsx](cases/rent-month/Feb.xlsx) | 1,400 | Jan, 1,000 | Feb, 1,400 |
| Feb-copy.xlsx | 1,250 | Jan, 1,000 | Feb, 1,250 |

**Observed** — Both writes exit 0 with two formulas calculated, zero out of date and zero refused. Both files immediately fail both comparisons, exit 1. Step 5 restores both matches.

**Expected** — The Linux guide recommends saving to a new file, and the agent instructions recommend recalculation before another program reads the saved values. When the filename is an input, the values here describe the old name. The instructions should warn that a successful write can leave those results stale. Recalculate a copy in place under its final name and check that file with diff before using its values.

**Reproduction** — 2/2 fresh folders, separate CLI processes for every step. In-place recalculation restored both matches in both files each time.
