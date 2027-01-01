# The worksheet says 7 but the saved chart still says 007

**Changing a site code from `007` to `7` updates the live chart. The XLSX keeps the old code in the chart's own copy of the text.** A reader that uses that copy gets the wrong series name or category label. Reopening in DNA Calc can hide the discrepancy because the live chart reads the worksheet again. I did not test another viewer.

## Two cells are enough

1. Enter `'007` in A1 and `29` in A2. The apostrophe makes the code text. Select A1:A2 and insert a column chart.
2. Save as XLSX and reopen. Replace A1 with `'7`. The series name is now `7` and the count is still 29. Save a copy.
3. Read A1 in `xl/worksheets/sheet1.xml` through `xl/sharedStrings.xml`: the text is `7`. In `xl/charts/dnaChart.xml` the series name under `c:tx` still refers to `Sheet1!$A$1`, but point 0 in its `c:strCache` says **`007`**. Saving again after reopening leaves the two spellings in the file.

| Edit | Live name | Name saved with the series | Count saved with the series |
|---|---|---|---:|
| Change `007` to `7` before the first save | `7` | `7` | 29 |
| Reopen, change `007` to `009` | `009` | `009` | 29 |
| Reopen, change `007` to `7` | `7` | `007` | 29 |
| Reopen, change `007` to `7` and 29 to 17 | `7` | `007` | 17 |

For **category labels**, enter `'007` and `Lake` in A1:A2 and 29 and 11 in B1:B2. Chart A1:B2. After reopening, changing A1 to `'7` leaves `007` under `c:cat`. Changing `Lake` to `Reed` as well makes the file store both new labels correctly. Changing the count alongside the code does not help.

## Save compares text as numbers

The [chart data](../../../crates/calc-doc-model/src/chart.rs#L36-L43) distinguishes text from numbers. The [refresh for existing charts](../../../crates/calc-doc/src/save/chart.rs#L1077-L1097) reads the chart part and [compares each list of points](../../../crates/calc-doc/src/save/chart/cache.rs#L86-L105) with the cells. [The comparison](../../../crates/calc-doc/src/save/chart/cache.rs#L158-L167) accepts two different spellings if both parse to the same number. It never receives the flag that says this list holds text. Both codes parse to 7, so Save leaves the old list alone. Changing another category forces the entire category list to refresh. The values are a separate list.

The [existing save test](../../../crates/calc-host/tests/kept_in_charts.rs#L665-L699) from dc-8gszy checks that a saved chart follows its cells when rows are hidden or values change. This example needs no hidden rows, formula or [spill in a new chart](saved-chart-counts.md). It already failed before the repair to that writer.

## Run the case

```sh
bash docs/reviews/codex/cases/entry.sh saved_chart_code target/chart-code-review
```

The [case](cases/entry.rs#L3579-L3620) checks the live name, count, reference and text type after reopening, Undo and Redo. The last comparison expected `7` and got `007` on clean isolated builds of master `fd42fad4f3091179e73cd275519fd8d919ed3bd7` and `671e2575ff407ae9144d204c1ad30a0591c709bc`. I used Classic's workbook commands on Linux x86-64, without a browser or live Excel.

I also compared 192 files each on `e29244f4d` and `fd42fad4f`, using column, bar and line charts and both typed text and formulas returning text. On each build the worksheet, LEN and live chart agreed throughout. **Of 96 edits after reopening, 36 left an old series name and 36 left an old category.** The failures were `007` to `7` and back, `7.0` to `7.00`, `12E1` to `120`, removing a leading space from ` 7`, and `-0` to `0`. All 24 changes from `007` to `009` or `N07` to `N7` worked, as did all 96 edits before reopening. Undo restored the original labels. Redo followed by full calculation repeated the results. I checked the references and 960 points per build directly in the XML.
