# Minor gridlines for the category axis never appear

**Open · 2026-12-29 · DNA Calc**

On a column chart, choose Primary Minor Vertical and set the lines to a bright color. The chart reports that color even after reopening, but the drawing is identical to the one before turning the lines on. On a bar chart the missing lines are horizontal instead.

## Reproduce

Run [gridlines](cases/chart-ink.rs) from the repository root with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/macros.sh chart-ink.rs "$(mktemp -d)" gridlines --nocapture
```

1. Enter City and Sales in A1:B1, then Rome 13, York 32 and Lima 26. Insert a column chart.
2. Show the minor gridlines for the axis with the cities. Set the gridlines' solid line color to `CA13DA`. Compare the drawing with the original, then Undo, Redo, save to XLSX and reopen.
3. Repeat on fresh charts, changing one of the axis or major/minor choices, then rotate the test by using bars.

| Colored gridlines drawn | Major, cities | Minor, sales | Minor, cities |
|---|---:|---:|---:|
| Columns | 4 | 28 | **0** |
| Bars | 4 | 28 | **0** |

**Expected:** at least one visible line in each set. The [menu offers all four choices](../../../apps/dna-grid/src/charts.rs#L67-L70) and the [workbook command](../../../crates/calc-host/src/chart_design.rs#L1974-L1988) enables the selected set. In each case the host reports the chosen solid color after Redo and after reopening. The comparison does not assume a particular number or spacing of minor lines.

Clean isolated master `b151143490d14831d2e46472727921456e0eb82c`, Linux, default host options, recalculated, 520 × 340 SVG. No Excel needed. The [existing test](../../../crates/calc-skin-host/tests/workbook.rs#L7363-L7369) checks the switch on a column chart's value axis. No matching omission found in the tracker or reviews.

## The axis matters more than the direction

The renderer checks [both sets on the value axis](../../../crates/calc-chart-render/src/svg.rs#L3013-L3036) but requests [only major lines on the category axis](../../../crates/calc-chart-render/src/svg.rs#L3099-L3110). Line and area charts also showed no change in the separate comparison. Both sets appeared on both axes of a scatter chart.
