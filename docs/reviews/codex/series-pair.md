# A sales chart loses both region names

**Open · 2026-12-30 · DNA Calc**

The legend calls both series **Sales**. So do all four column labels. The two series are actually Sales North and Sales East, with different amounts. The names are intact in the saved file and in `Series.Name`. A macro copying `DataLabel.Text` loses the region just like the chart.

## Put the region in the second cell

Run the [two cases](cases/series-pair.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh series-pair
```

1. Make a clustered column chart with January and February amounts of 12 and 28 in one series, 37 and 13 in the other. Put Sales and West in E1:F1 and Sales and East in E2:F2. Link the series names to those two ranges. Set the data labels to show only the series name.
2. Read both names and the first label of each series. Change F1 to North, save an XLSM copy, reopen, rebuild and read again.
3. Repeat with G1 and G2 joining the two cells with a space, using `=E1&" "&F1` and `=E2&" "&F2`. Link each name to its one joined cell instead.

| When | Series.Name in both cases | Label from two cells | Label from joined cell |
|---|---|---|---|
| Before edit | Sales West / Sales East | Sales / Sales | Sales West / Sales East |
| After reopening | Sales North / Sales East | Sales / Sales | Sales North / Sales East |

**Expected:** each label gives that series' name. [Microsoft specifies this for ShowSeriesName](https://learn.microsoft.com/en-us/office/vba/api/excel.datalabels.showseriesname). DNA Calc [accepts names in several cells](../../../crates/calc-host/src/chart.rs#L2274-L2279). Excel's recorded names include [both cells](../../../crates/calc-host-vba/tests/fixtures/real-macros-13/excel.tsv#L95) and [all three cells](../../../crates/calc-host-vba/tests/fixtures/real-macros-2/excel.tsv#L121-L125) with spaces between them. No live Excel run.

Both interpreter and JIT reproduced the table on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, en-US, default calculation, no random inputs. The command reports two failing comparisons. A single series with its name in B1:C1 also lost the second word.

## The file keeps both words

Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `regions.xlsm` or `joined.xlsm` for the command. In `xl/charts/dnaChart.xml` the first file has both two-cell references, with Sales and North, Sales and East in the respective caches. Both series have `showSerName=1` and `showVal=0`.

I reopened both files in the host and inspected `calc_chart_render::chart_svg` at 1024 by 580. The two legend entries and four labels all read Sales in `regions.xlsm`, even after changing North to South, Undo and Redo. In `joined.xlsm` the legend and labels followed North, South, North, South. All four plotted amounts agreed throughout.

**Hypothesis:** [Series.Name](../../../crates/calc-host/src/automation/report_draw.rs#L1240-L1249) uses [all the cells](../../../crates/calc-host/src/chart.rs#L1385-L1401) but the [chart view](../../../crates/calc-host/src/chart.rs#L918-L926) stops at the first. Both the [macro label](../../../crates/calc-host/src/automation/chart_labels.rs#L291-L296) and [drawn label](../../../crates/calc-chart-render/src/svg.rs#L4616-L4622) use the view. Check the chart's data table and automatic trendline names too. No prior report found in the trackers or reviews.
