# Reversing the scale hides the change between two amounts

**Open · 2026-12-29 · DNA Calc**

On a line chart, an increase from 10 to 90 and a fall from 80 to 30 both get bars less than a pixel tall when the value axis runs downwards. The lines still show the full differences. Reopening the XLSX leaves the bars wrong. Turning off reverse order restores them.

## Reproduce

Run the [two-category case](cases/reverse-bars.rs) from the repository root with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/macros.sh reverse-bars.rs
```

1. Enter `Site, East, West` in A1:C1, `Plan, 10, 80` below it and `Actual, 90, 30` in row 3. Make a line chart with the two rows as series.
2. Add high-low lines and up/down bars. Set the value axis to 0 through 100, major unit 10. Reverse the order of values, then restore normal order.
3. In each state compare the two ends of each bar with its high-low line, before and after saving in memory and reopening.

| Site | Bar height, normal | High-low span, reversed | Bar height, reversed | Bar height, restored |
|---|---:|---:|---:|---:|
| East | 146.3 | 146.4 | **0.8** | 146.3 |
| West | 91.5 | 91.5 | **0.8** | 91.5 |

**Expected:** with exactly two series the first and last values are also the two extremes. Both marks must span the same points. [Reversing the scale](../../../crates/calc-host/src/chart.rs#L2711-L2724) reflects their positions. The chart keeps all four amounts and the high-low lines reach the plotted points. The check allows 0.11 pixels for rounding coordinates and lengths separately.

Reproduced on clean isolated master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux, default host settings, 480 × 288 SVG. Both reversed bars failed twice. All eight normal and restored checks agreed. No Excel comparison. The existing [dc-zjsg.6 test](../../../crates/calc-chart-render/src/svg.rs#L7230-L7256) checks the top of the first bar with ordinary axis order. I found no prior report of this reversal.

## The higher amount moves below the lower one

The [line renderer](../../../crates/calc-chart-render/src/svg.rs#L3462-L3477) uses the larger amount's position for the top and clamps a negative height to 0.75. East's rectangle starts at 214.1 instead of 67.7. The [stock renderer](../../../crates/calc-chart-render/src/svg.rs#L3402-L3418) uses the same ordering. The host refuses editing a stock axis, so I also opened a pair of stock files made with XlsxWriter 3.3.7, one with `reverse: True` on the value axis. For five days opening at one extreme and closing at the other, every reversed body measured 0.8 before and after reopening. All five ordinary bodies matched their spans both times. Check logarithmic scales as well.
