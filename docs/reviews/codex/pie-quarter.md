# A pie groups exactly 25% with the amounts below 25%

**Open · 2026-12-29 · DNA Calc**

A Pie of Pie chart groups 97 and 194 under “Other” and displays **291 instead of 97**. The second amount is exactly a quarter of sales and should stay in the main pie. The same error affects Bar of Pie, both before and after reopening the XLSX.

## Reproduce

Run the [macro](cases/pie-quarter.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh pie-quarter
```

1. Chart A, B and C with sales of 97, 194 and 485. Turn on value labels.
2. Split by value at 194. Read B's `SecondaryPlot` and the value of “Other”.
3. Split by percentage at 25 instead. Read both again, then save, reopen and repeat.

| Split | B in second plot | Other |
|---|---|---:|
| Below 194 | False | 97 |
| Below 25% | **True** | **291** |
| Below 25%, reopened | **True** | **291** |

**Expected:** False and 97 throughout. The total is 776. A quarter is exactly 194. Microsoft specifies [less than](https://learn.microsoft.com/en-us/office/vba/api/excel.xlchartsplittype) for both thresholds. With sales of 1, 2 and 5, the same proportions, only A moves. Multiplying those amounts by 96 or 98 also keeps B in the main pie, but multiplying by 97, 161 or 194 moves it.

The saved XML keeps `percent` in `c:splitType` and 25 in `c:splitPos`. Reading the file and drawing both kinds at 600 × 360 with category names turned on gave `Other, 291` with B in the secondary plot. This changes which amounts the chart groups, independently of the known difference for the percentage on “Other” in `chart-kinds/known.txt`. The macro leaves percentage labels off.

Reproduced on clean isolated master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux, en-US, automatic calculation, interpreter and JIT. No live Excel test. The existing [split recording](../../../crates/calc-host-vba/tests/fixtures/chart-kinds/excel.tsv#L476-L483) uses six shares of 21, none exactly 15%. I found no previous report of this boundary case.

## Where to look

The [percentage comparison](../../../crates/calc-host/src/chart.rs#L389-L405) multiplies the amount by a rounded scale. In binary64, 194 × (100 ÷ 776) gives 24.999999999999996, below 25. The [chart](../../../crates/calc-host/src/chart.rs#L1118-L1127) and [VBA](../../../crates/calc-host/src/automation/chart_settings.rs#L802-L811) use the same list of points. Check values immediately above and below each threshold too.
