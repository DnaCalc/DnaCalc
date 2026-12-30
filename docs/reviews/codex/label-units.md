# A macro drops kg from a chart label that still shows it

**Open · 2026-12-30 · DNA Calc**

Set the chart labels to show kilograms independently of the source cells. When the cells go back to General, the chart still shows **12 kg**, but a macro reading the label saves **Weight 12** in the report. Its `Text` and `Caption` both change as if the formats were still linked.

## Change only the source format

Run the [linked and unlinked cases](cases/label-units.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh label-units
```

1. Plot Jan 12 and Feb 37 as columns with value labels. Format the two numbers as `0" kg"`. Leave the labels linked for the control. In the other case set `Series.DataLabels.NumberFormat` to the same code, which unlinks them.
2. Read the link flag and the first label's `Text` and `Caption`. Change only B2:B3 to General, rebuild and read again.
3. In the unlinked case put `"Weight " & s.Points(1).DataLabel.Text` in D1, formatted as text. Save an XLSM copy, reopen and rebuild.

| Label format | NumberFormatLinked | Text and Caption before | Expected after | Actual after |
|---|---|---|---|---|
| Follows source | True | 12 kg | 12 | 12 |
| Own `0" kg"` | False | 12 kg | 12 kg | 12 |

The first label still reads 12 through VBA on reopen. D1 holds `Weight 12` instead of `Weight 12 kg`. Both interpreter and JIT reproduced the table on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, en-US, default calculation. The command reports two failures. No random inputs or live Excel run.

## The chart and the saved format agree

Microsoft defines [Caption](https://learn.microsoft.com/en-us/office/vba/api/excel.datalabel.caption) as the data label text and [NumberFormatLinked](https://learn.microsoft.com/en-us/office/vba/api/excel.datalabel.numberformatlinked) as whether the label follows cell formatting. The [host test](../../../crates/calc-host/tests/automation.rs#L13354-L13371) checks the flag and saved format. The example checks the text too.

Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `weights.xlsm` for the command. In `xl/charts/dnaChart.xml` the value labels have `sourceLinked="0"` with `0" kg"`. I reopened this file and read the output of `calc_chart_render::chart_svg` at 1024 by 580: **12 kg** and **37 kg**. In `xl/worksheets/sheet1.xml` D1 points to `Weight 12` in `xl/sharedStrings.xml`. An independent test with a label formatted `0%` over General also gave 0.25 through VBA while the drawing said 25%. No prior report found in the trackers or reviews.

**Hypothesis:** the [view](../../../crates/calc-host/src/chart.rs#L997-L1020) has both sets of strings. The [drawing](../../../crates/calc-chart-render/src/svg.rs#L4635-L4638) prefers the label's own format. The [macro](../../../crates/calc-host/src/automation/chart_labels.rs#L291-L305) takes the cell's string and [Caption](../../../crates/calc-host/src/automation/chart_more.rs#L264-L265) uses the same answer. Check single-point overrides and percentage-only pie labels too.
