# Centering one label changes 25% to 0.25

**Open · 2026-12-30 · DNA Calc**

A chart of two monthly shares shows **0.25** beside **75%** after a macro centers January's label. Both labels still have the same percentage format. The mixed display survives saving and reopening. The underlying amounts do not change.

## Move January's label only

Run [label_position](cases/chart-ink.rs#L101-L148) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh chart-ink.rs "$(mktemp -d)" label_position --nocapture
```

1. Make a clustered column chart of January 0.25 and February 0.75 from General cells. Set `s.HasDataLabels = True` and `s.DataLabels.NumberFormat = "0%"`.
2. Set `s.Points(1).DataLabel.Position = xlLabelPositionCenter`. Read that label's number format and whether it follows the cells. Check the two data labels in the chart drawing, save an XLSX copy and check again on reopening.
3. Compare with leaving the label in place and with centering it and setting that same `0%` code directly on the point.

| January label | NumberFormat / NumberFormatLinked | Live drawing | Reopened drawing |
|---|---|---|---|
| Original | 0% / False | 25%, 75% | 25%, 75% |
| Centered | 0% / False | **0.25**, 75% | **0.25**, 75% |
| Centered, same format restated | 0% / False | 25%, 75% | 25%, 75% |

**Expected:** all three show 25% and 75%. The [position setter](../../../crates/calc-host/src/automation/chart_labels.rs#L636-L652) changes only position. The [point inherits the series format](../../../crates/calc-host/src/automation/chart_labels.rs#L461-L469) and [keeps inheriting it](../../../crates/calc-host/src/automation/chart_labels.rs#L511-L514) unless given its own. This case checks the drawing without reading `DataLabel.Text`. In the separate [macro reader fault](label-units.md), the drawing is right.

Reproduced on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, default host settings, VBA interpreter, 520 × 340 SVG. The test flags two of six drawings. No random inputs or live Excel run. In a separate XLSM test on both VBA engines, January still reported `0%` and False on reopening. In `xl/charts/dnaChart.xml` the series kept `formatCode="0%" sourceLinked="0"`, and the first point had position `ctr` with no format of its own. Its plotted value was still 0.25. No prior report found in the trackers or reviews.

**Hypothesis:** the [chart view](../../../crates/calc-host/src/chart.rs#L1011-L1019) takes all settings from the point when it has any, even just a position. Its formatted values were absent for January and `75%` for February. The [drawing](../../../crates/calc-chart-render/src/svg.rs#L4635-L4638) then falls back to January's cell text. Check labels with only a font change and pie labels that show percentages too.
