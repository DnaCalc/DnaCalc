# A saved chart can put the right count under the wrong label

**[Repaired on January 2](https://github.com/DnaCalc/DnaCalc/commit/b8e43959d2b44070d57189fbcd13fd0b304af484).** On clean `9433c0ba3` the saved label for 37 is Robin. All 517 save histories matched the model with `UseCurrentExtent = TRUE`. The worksheet and chart XML agreed on 1,035 points and 516 empty positions. The examples below describe the earlier build.

**The worksheet and live chart say Robin 37. The chart inside the XLSX says Wren 37 and Robin 0.** When a formula fills fewer cells than it did on opening, the file can keep the old labels but update the counts. It can also keep old counts. Reopening in DNA Calc hides the difference because the chart reads the worksheet again. I did not test another viewer.

## One change gives Robin's count to Wren

1. Put `Wren` and `Robin` in D1:D2, and `29` and `37` in E1:E2. In A1 enter `=FILTER(D1:D2,E1:E2>0)`. In B1 enter `=SUMIF(D1:D2,A1,E1:E2)` and in B2 enter `=SUMIF(D1:D2,A2,E1:E2)`.
2. Select A1:B2 and insert a column chart with the birds as category labels. Save as XLSX and reopen. The chart and worksheet both show Wren 29 and Robin 37.
3. Change E1 to `0` and save. FILTER now returns only Robin. The chart's saved counts update to 37 and 0, but its labels stay Wren and Robin. The first point now pairs a bird and a count that never went together.

Making the chart just **after** reopening instead gave Robin 37 and a blank label for 0. Only `xl/charts/dnaChart.xml` differed between the two files. Undo restored the original pairs. Redo repeated the error, even with full calculation. Reopening the stale file and saving again kept the error. Editing an unrelated cell after that reopen made the next save refresh the labels.

The [label case](cases/entry.rs#L3889-L3942) failed only the last comparison on clean isolated master `66102d6db340887231bcb829c1d278201c811a18`. Run it from the repository root:

```sh
bash docs/reviews/codex/cases/entry.sh shortened_chart_labels target/shortened-chart-review
```

In 120 further trials I sorted four counts, kept two, undid, redid, then grew the list to three and four in a different order. I used typed cells, formulas filling either column, two separate formulas and one formula filling both. I checked the live and reopened charts in 1,440 states. All agreed with the worksheet. Of 720 saved charts, **24 kept only old labels, 24 kept only old counts and 48 kept both**. In 16 files a current count had the wrong label. All 12,480 worksheet entries and 1,200 vacated cells agreed with the expected lists. No chart made after reopening failed.

## Only the chart part differs

1. Put `2` in B1 and `=SEQUENCE(B1,1,B1)` in A1. A1:A2 show 2 and 3. Select A1:A2 and insert a column chart.
2. Save as XLSX and reopen. Change B1 to `1`. The formula now fills just A1. Save again.
3. Repeat, inserting the chart just **after** reopening while B1 is still 2. Make no other change to the steps.

| When the chart was made | Worksheet and live series after the edit | Points in `xl/charts/dnaChart.xml` |
|---|---|---|
| Before reopening | 1, blank | 0 = 2, 1 = 3 |
| After reopening | 1, blank | 0 = 1, no point at 1 |

Both files have `Sheet1!$A$1:$A$2` and two slots. A blank leaves a slot without a point. Both worksheets save the formula with `ref="A1"`, result 1 and no A2 cell. Every part except the chart matched byte for byte. The same difference occurred with ordinary Save and Save Copy through the native workbook session, without requesting a rebuild on opening.

## One empty cell can keep a whole list of old points

The [host saves the current spill](../../../crates/calc-host/src/save.rs#L536-L555). After the edit the [array definition](../../../crates/calc-host/src/state.rs#L1752-L1762) still covers the original A1:A2. I checked that it includes A2 even though the current result does not. The [test for an unknown cell](../../../crates/calc-doc/src/save/author.rs#L2048-L2054) accepts **either** extent. For A2, [known_points](../../../crates/calc-doc/src/save/chart/cache.rs#L130-L141) finds no input, no calculated value and a positive answer from that test. It returns no list. The [refresh](../../../crates/calc-doc/src/save/chart/cache.rs#L90-L106) handles labels and counts separately. It keeps the whole old list that includes A2, even the point for A1 whose new value is known. In the bird example B1 and B2 both have results, so the counts update independently.

Full calculation did not help. Entering 47 in A2 updated both saved points to 1 and 47. Undo brought back 2 and 3 in the file while the live chart showed 1 and a blank. Keeping the chart but replacing two typed counts with the formula **after** opening worked. So did changing two typed counts to 1 and a blank. The [new chart](saved-chart-counts.md) and [text label](saved-chart-code.md) repair cases still pass. The [existing save check](../../../crates/calc-host/tests/kept_in_charts.rs#L665-L699) for dc-8gszy covers edits and hidden rows, without a spill shrinking.

## Run the worksheet case and the model

```sh
bash docs/reviews/codex/cases/entry.sh shortened_chart_counts target/shortened-chart-review
```

The [case](cases/entry.rs#L3832-L3887) fails only its final comparison on clean isolated master `4974091d491229201794352fef264aaa77b24990` with Rust 1.94.1, Bash and jq on Linux x86-64. It checks the calculated result, empty cell and uncached live series before and after reopening, then reads the [points from the file](../../../crates/calc-doc-model/src/chart.rs#L36-L43). No browser or live Excel.

Run TLC 2.19 with the [model](cases/ChartExtent.tla) and [configuration](cases/ChartExtent.cfg) together. With `tlc` on the path, run `tlc -workers 1 ChartExtent` in that directory. The shortest failure is `<<0, 1, 0>>`. Here the chart covers A1:A3, B1 starts at 3, and 0 means save and reopen. The first save holds 3, 4 and 5. Change B1 to 1 and save again. The sheet holds just 1, but the chart still holds 3, 4 and 5.

The first model missed four of 189 histories of up to six actions. In all four, after reopening a stale file I changed B1 and typed its opening value back. [Save can leave the file unchanged](../../../crates/calc-doc/src/save/author.rs#L701-L733). All its parts matched the previous save. Including that rule predicted all 189 histories and all **328 further seven-action histories**, 115 of them stale. Across all 517, the live series always agreed and **173 saved series differed**. I checked the worksheet and chart XML for each one. With `UseCurrentExtent = TRUE`, TLC passed agreement and progress in 1,930 states. That tests a change to the model only.

## Sorted counts have the same problem

Compared `SORT(UNIQUE(A1:A4))` and `SORT(TAKE(A1:A4,B1))` with separate SMALL or LARGE formulas. Made a tie or shortened the input, undid, redid, changed a remaining count and grew the list again. Tried ascending and descending order, charts starting on the first or second value, lines and columns, Automatic and Manual with Calculate. With counts 29, 11, 53 and 37, replacing 37 with 11 left 11, 29, 37 and 53 in the saved chart instead of 11, 29 and 53.

On each of `f46b6d427` and `4974091d4`, all 1,152 live and reopened states agreed with the worksheet in 96 trials. In 480 files, 96 of 960 saved series kept old points, all when the chart and the longer formula result had been reopened together. Of 2,592 expected points, 2,424 matched and 168 had the wrong value. There were also 96 extra points. All 6,432 worksheet values and 288 vacated positions were right. All 480 file pairs matched part for part between builds.
