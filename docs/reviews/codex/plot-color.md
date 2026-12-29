# A pie or doughnut ignores its plot area's colors

**Open · 2026-12-29 · DNA Calc**

Format Plot Area accepts a blue fill and a purple outline. Both colors are still selected after saving and reopening. Neither color appears anywhere in the drawing of a pie or a doughnut. On a column chart the same edit shows both.

## Reproduce

Run [plot_area](cases/chart-ink.rs) from the repository root with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/macros.sh chart-ink.rs "$(mktemp -d)" plot_area --nocapture
```

1. Start with a new workbook. Enter City and Sales in A1:B1, then Rome 13, York 32 and Lima 26. Make a doughnut chart.
2. Select Plot Area in Format Chart Element. Set the fill to `1254EA` and the line to `CA13DA`. Compare the chart before and after accepting the changes.
3. Undo, Redo, save as XLSX and reopen. Check the plot's own colors and the drawing. Repeat with a pie and with columns.

| Chart | Reported fill and outline after reopening | Colors drawn | Drawing changed |
|---|---|---|---|
| Columns | Both | Both | Yes |
| Pie | Both | **Neither** | No |
| Doughnut | Both | **Neither** | No |

**Expected:** the plot shows its chosen fill and outline. The [format window lists the chart's own parts](../../../apps/dna-kit/src/dialogs/chart_part.rs#L56-L63). The [host offers both settings for the plot](../../../crates/calc-host/src/chart_design.rs#L645-L671) and deliberately withholds fill for parts whose inside it does not draw. Here even the complete SVG before saving is byte-for-byte unchanged. An outline hidden behind slices would still be in the SVG.

Reproduced on clean isolated master `b151143490d14831d2e46472727921456e0eb82c`, Linux, default host settings, recalculated, 520 × 340 SVG. No assumption about Excel's plot dimensions. The earlier dc-oxh8w.31 work covers reading and writing colors. No matching drawing loss found in the tracker or reviews.

## The plot background is missing

The [column path](../../../crates/calc-chart-render/src/svg.rs#L3010-L3012) draws [the plot background](../../../crates/calc-chart-render/src/svg.rs#L2859-L2880). The [pie and doughnut path](../../../crates/calc-chart-render/src/svg.rs#L4197-L4230) draws the slices and labels without that step. Check split pies and charts with more than one ring as well.
