# A doughnut chart gives Actual amounts the color of Budget

**Open · 2026-12-29 · DNA Calc**

The chart draws the correct amounts and rings. But the small squares beside the numbers identify **all four amounts as Budget**, including the two on the blue Actual ring. The error appears in the original session and after reopening.

## Reproduce

Run the [worksheet macro and SVG comparison](cases/doughnut.rs) from DnaCalc with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh doughnut.rs
```

1. Plot East and West. Set Budget to 47 and 11, Actual to 22 and 35. Give Budget a solid red fill and Actual a solid blue fill.
2. Show each amount with its legend key. Compare a clustered column chart and a doughnut chart made from identical inputs. Save each as XLSM and reopen.
3. In the SVG from `chart_svg`, compare each number's key with the mark for that value. All four amounts are distinct.

| Series | Actual marks, both charts | Column label keys | Doughnut label keys |
|---|---|---|---|
| Budget, 47 and 11 | Red | Red | Red |
| Actual, 22 and 35 | Blue | Blue | **Red** |

**Expected:** Actual's keys should be blue. A [legend key identifies the series or point it represents](../../architecture/OBJECT_MODEL.md#L930-L931). There are no point overrides. Reversing the two colors gave four blue keys. Asking for keys only on the outer ring gave none, only on the inner ring gave four. The same settings worked on columns. In an XLSX comparison the chart XML kept both distinct fills and the requested `showLegendKey` settings. The saved amounts and colors are intact.

Reproduced on clean isolated master `278a68fb4147d0d954cb6c0c8b82d635f5a2d31e`, Linux, default host options, synthetic Guarded worksheet macro, interpreter, recalculated, 600 × 360 SVG. No live Excel comparison. The older dc-piw0.11 case concerned refusing a second series. This chart accepts and draws both. I found no previous report of the wrong keys.

## Where to look

The [ring loop](../../../crates/calc-chart-render/src/svg.rs#L4223-L4230) knows the series. The [slice label](../../../crates/calc-chart-render/src/svg.rs#L4378-L4386) has `data-point` but lacks `data-series`. [The reader defaults to series zero](../../../crates/calc-chart-render/src/svg.rs#L1294-L1299) and [takes that series' key setting and color](../../../crates/calc-chart-render/src/svg.rs#L1429-L1452). Both second-ring labels have that missing attribute in the failing SVG. Check moved and rotated outer labels as well. The [existing key test](../../../crates/calc-chart-render/src/svg.rs#L7143-L7160) sets keys on the first series.
