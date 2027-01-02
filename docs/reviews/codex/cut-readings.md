# Cut leaves a sparkline reading the old cells

**A regular chart rises from 11 to 47 while a sparkline of the same counts falls from 47 to 11.** Cut the counts to a blank column, then reuse the old column for a different site. The formula and the regular chart follow the move. The sparkline switches sites. Saving and reopening keeps the error. Both sites total 87.

**Check the range before reusing the cells.** Select the sparkline and use [Edit Single Sparkline's Data](../../../apps/dna-kit/src/dialogs/sparklines.rs#L120-L132) to point it at the new location. If you moved the dates, change the [Sparkline Date Axis](../../../apps/dna-kit/src/dialogs/sparklines.rs#L198-L210) instead. Both corrections survived another save and reopen in the cases below.

## One move blanks the line

1. Put 11, 29, 47 in B2:B4. Insert a line sparkline in F2 for those cells. Put `=B4-B2` in G2. Save as XLSX and reopen.
2. Cut B2:B4 and paste into blank D2:D4. **Do not move F2.** G2 still gives 36. The line disappears. Undo brings it back. Redo blanks it again.
3. Put 47, 29, 11 in B2:B4. Save and reopen. G2 reports **+36**. The line in F2 **falls by 36**. Setting its data range to D2:D4 restores the rise.

For a second check, define `SiteCounts` as `=Sheet1!$B$2:$B$4` and insert a column chart of B2:B4 before the move. The name and the column chart both follow D2:D4, even if D2:D4 is on Sheet2. Neither is required for the fault.

## Moving only dates shifts the peak

On a fresh sheet put 11, 47, 29 in A2:A4. Give the line in F2 those counts and the dates **45658, 45659, 45666** in B2:B4. Enter `=(B3-B2)/(B4-B2)` in G2. This gives the position of 47, the highest count, as a fraction of the interval. Save and reopen, then cut B2:B4 to D2:D4. Refill B2:B4 with **45658, 45665, 45666**. Only the middle date differs.

| After reopening | Count at the peak | Position within the interval |
|---|---:|---:|
| Formula using D2:D4 | 47 | 1/8 |
| Sparkline in the grid and Print Preview | 47 | **7/8** |
| Sparkline after setting the date axis to D2:D4 | 47 | 1/8 |

The count series never moved. Before the old dates were replaced, both grid and preview supplied the three counts without date positions.

## The move misses two kinds of reference

The [Cut path](../../../crates/calc-host/src/copy.rs#L2619-L2621) says [outside references, including charts, follow the moved cells](../../../crates/calc-host/src/copy.rs#L1857-L1925). It rewrites [regular chart sources](../../../crates/calc-host/src/chart.rs#L1959-L2003), formulas and names. A sparkline reads [its own data range and its group's date range](../../../crates/calc-host/src/sparklines.rs#L207-L240). Their [reference adjustment](../../../crates/calc-host/src/sparklines.rs#L290-L330) accounts for row and column insertions and deletions. Neither range follows this Cut. [The grid skips a line with no numbers and derives positions from the dates it receives](../../../crates/calc-skin-host/src/sparklines.rs#L120-L136).

In the worksheet XML the sparkline's `xm:sqref` correctly stays put. Its `xm:f` still names `Sheet1!B2:B4`. Changing **only that reference** in copies restored all 720 blank and 480 reversed series. Pointing the 720 correct controls at a different slot broke all 720. The regular chart, name and formula values still agreed. For the date case the stale `xm:f` belongs to the group, above the individual line.

This differs from [cutting the cell that contains the sparkline](cut-line.md). Here there is no chart in the cut area. Moving a chart with its cell would not repair this case. The two input ranges need to follow the moved data, or the command should stop before separating them. [Windows Excel question](excel-questions/shift-line.md#does-a-sparkline-follow-its-counts-and-dates). This report establishes the disagreement within DNA Calc. It does not claim a Windows Excel result.

## The worksheet exposed the mismatch

Before looking at the source-update code, I asked whether a formula, name, regular chart and sparkline keep reading the same set after moving it. [Readings.tla](cases/Readings.tla) allows two moves into vacant cells, a change to the middle count, reuse of a vacated range and a save in any legal order. TLC checked **352 states** and produced 120 complete histories. Leaving one reference behind deliberately broke `Same` after a single move. That tested the model. **Replaying the histories in Classic** identified the sparkline as the reader that actually stayed behind.

After the first 96 trials, which already included reuse, I asked TLC for a case that would pass a check of the total after a save. With reference 4 fixed it violated `StillRising`:

| Step | B2:B4 | D2:D4 | Formula, name and column chart | Sparkline |
|---|---|---|---|---|
| S: save | 11, 29, 47 | empty | B, rising | B, rising |
| M: cut B to D | empty | 11, 29, 47 | D, rising | B, blank |
| R: reuse B | 47, 29, 11 | 11, 29, 47 | D, rising | **B, falling** |

The full Classic run used rows and columns, one or two sheets, new and reopened books, and Undo and Redo for each change. In 960 trials and 14,400 observations, only the sparkline differed, 8,960 times. Of 1,920 intermediate and final files, 48 had reversed lines **and equal totals**. Checked 9,600 saved inputs, 40,320 formulas and results, the name, the sparkline reference and all 5,760 ordinary chart points.

The [interrupted replay](cases/handoff/readings.rs) uses the same model with one evaluation per turn. It saves a copy at S, rebuilds it on one thread and continues the original. In 240 trials it made 72 saves during calculation, cancelled 360 calculations and observed 4,080 dependent evaluations on workers in forced calculations with lowered thresholds. Of 1,200 observations, **620 disagreed only on the sparkline**. The model with the fourth reference fixed predicted every observation. No hang, crash or wrong worker answer observed.

## Even a weighted sum can miss a change of dates

[Lean](cases/Readings.lean) checked that weighting three counts by 1, 2, 3 distinguishes the reversed series. It also checked a stronger case for dates: take the following day offsets from one start and multiply them all by the same positive step.

| Dates | Five offsets | Sum | Sum weighted by 1 through 5 | Third point |
|---|---|---:|---:|---:|
| Original | 0, 1, 11, 12, 16 | 40 | 163 | 11/16 |
| Replacement | 0, 4, 5, 15, 16 | 40 | 163 | 5/16 |

Use counts 11, 29, 47, 23, 17. Both sets of dates increase and have the same endpoints. **The peak crosses the midpoint.** Starting at 45658, with steps of 1 to 32 days, both directions, rows and columns, new and reopened sheets, all 256 trials showed the predicted error. With a 32-day step the peak moved by 192 days. Resetting the date range restored all 256. Checked 2,048 grid and preview pairs and 512 saved files. Lean proves the arithmetic, not the workbook behavior.

## Run the checks

Native Linux against isolated [cf102e720](https://github.com/DnaCalc/DnaCalc/commit/cf102e7201fd4f13f3dc873e228de0b7c5bf5c8e). The [short case](cases/entry.rs#L5180-L5259) uses Classic workbook commands and reads the grid and Print Preview data. No browser, physical keystrokes or live Excel. From the repository root:

```sh
cases=docs/reviews/codex/cases
out="$PWD/target/cut-readings"
mkdir -p "$out"
cp "$cases"/Readings.{tla,cfg} "$out/"
lean -DwarningAsError=true "$cases/Readings.lean"
(cd "$out" && tlc -workers 1 -dump orders Readings.tla)
```

Run the short case and replay separately. Both fail at their final comparisons on this build:

```sh
bash "$cases/entry.sh" cut_readings "$out"
READINGS_DUMP="$out/orders.dump" "$out/entry" --exact handoff::readings::moved --nocapture
```

To see the counterexample, set `LeftBehind = 4` and `INVARIANTS One StillRising` in the copied configuration. Run `tlc -workers 1 Readings.tla` there. To compare the faulty predictions with the worksheet, keep `LeftBehind = 4`, check just `INVARIANT One` and run `tlc -workers 1 -dump fixed Readings.tla`. Use `fixed.dump` in the replay. Agreement with this deliberately faulty model identifies the behavior. Only agreement with the original model would pass the property.
