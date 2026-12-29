# A chart labels a one-cent minimum as zero

**Open · 2026-12-29 · DNA Calc**

A value axis with a fixed minimum of **0.01** shows **0.00** at the bottom. Changing only the tick spacing brings the cent back. The workbook preserves the correct minimum, so reopening it draws the same wrong label.

## Reproduce

Run the [chart case](cases/axis-cent.rs) from the repository root with Rust, Bash and jq:

```sh
bash docs/reviews/codex/cases/macros.sh axis-cent.rs
```

1. Open a copy of `crates/calc-host/tests/fixtures/dc_6yw/charts.xlsx`. Set B2 to 20000000 and B3 to 60000000.
2. On the first chart, set the value axis to 0.01 through 90000000.01. Use number format `0.00` and major unit 30000000.
3. Read the tick values and the rendered SVG, save as XLSX in memory, reopen and repeat. Compare with a major unit of 5000000.

| Major unit | Stored minimum | First label | Second label | Last label |
|---:|---:|---:|---:|---:|
| 5000000 | 0.01 | 0.01 | 5000000.01 | 90000000.01 |
| 30000000 | 0.01 | **0.00** | 30000000.01 | 90000000.01 |

**Expected:** the first tick of this linear scale is its [minimum](../../../crates/calc-host/src/chart.rs#L2614-L2626). Zero is outside the specified interval. Both charts have exactly the same minimum bits, but the second gives zero even before number formatting. A minimum of 0.04 works at the larger spacing too.

Reproduced on clean isolated master `c10a5086e8bcc67b368df77d92dec08cc329103e`, Linux, default host options, recalculated, 840 × 440 SVG. No Excel comparison. The earlier dc-zjsg.13 work concerns automatic bounds. I found no matching report for this fixed bound.

## Where the cent goes

The [tick calculation](../../../crates/calc-host/src/chart.rs#L2748-L2753) replaces every tick smaller in magnitude than one billionth of the step with zero, including the first tick. At 30000000 that threshold is 0.03. The [renderer](../../../crates/calc-chart-render/src/svg.rs#L3029-L3048) labels the replaced value. Check the opposite end of a negative scale too. Keep the original control: −0.6 plus three steps of 0.2 should still show zero.
