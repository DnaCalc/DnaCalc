# A new chart loses dashed lines on its first save

**Open · 2026-12-29 · DNA Calc**

A line chart can use dashed drop lines and high-low lines to distinguish them from the series. Both sets become solid after saving and reopening. If the chart was saved and reopened once before choosing Dash, both settings survive.

## Reproduce

From the repository root with Bash, Rust and jq, run the [workbook case](cases/line-dashes.rs):

```sh
bash docs/reviews/codex/cases/macros.sh line-dashes.rs
```

1. Use a new workbook with `Site,East,West`, `Plan,10,80` and `Actual,90,30` in A1:C3. Insert a line chart and show its drop lines and high-low lines.
2. In Format Chart Element choose Dash for the drop lines, then Dash for the high-low lines. Undo and redo the second choice.
3. Save a copy as XLSX and reopen it. Compare with saving and reopening once between steps 1 and 2.

| When formatted | Dashed strokes after Redo, drop / high-low | After reopen | Expected |
|---|---:|---:|---:|
| After first reopen | 2 / 2 | 2 / 2 | 2 / 2 |
| On the original chart | 2 / 2 | **0 / 0** | 2 / 2 |

All four strokes are still present. The same [Dash command](../../../apps/dna-kit/src/dialogs/chart_part.rs#L137-L146) is accepted and the [renderer](../../../crates/calc-chart-render/src/svg.rs#L317-L324) shows the setting before saving in both runs. Undo leaves just the drop lines dashed in both. An intervening file round trip should not determine whether this edit persists.

Reproduced on clean isolated master `b151143490d14831d2e46472727921456e0eb82c`, Linux, default host settings, recalculated, 480 × 288 SVG. Deterministic, no Excel needed. The [existing formatting test](../../../crates/calc-skin-host/tests/workbook.rs#L8102-L8141) checks the new properties and their reversal in memory. I found no matching first-save report in the tracker or reviews.

## The saved chart lacks the pattern

In `xl/charts/dnaChart.xml`, the failing copy has empty `c:dropLines` and `c:hiLowLines` elements. The control includes `<a:prstDash val="dash"/>` in each. The [new plot writer](../../../crates/calc-doc/src/save/chart/analysis.rs#L247-L257) uses [an outline with `dash: None`](../../../crates/calc-doc/src/save/chart/create.rs#L62-L88). The [existing-line writer](../../../crates/calc-doc/src/save/chart/analysis.rs#L308-L330) can write the full paint. Check adding these lines for the first time to a previously saved chart too.
