# A macro cannot read the last label the chart counts

**Open · 2026-12-29 · DNA Calc**

A macro that loops from 1 to `DataLabels.Count` stops with error 1004 at the last label on a Pie of Pie or Bar of Pie chart. The label is there. Reading it through the point works, including after reopening the file.

## Reproduce

Run this [macro](cases/other-label.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh other-label
```

1. Make a pie from P1 to P4 with values 1, 2, 3 and 4. Show the values as data labels.
2. Read the last label using the count returned by the series' own `DataLabels` collection. Compare the same index through the point, collection and series.
3. Repeat on a Pie of Pie. The last two amounts form the additional slice “Other”.

| Chart | Points and labels counted | Point's label | `labels.Item(n).Text` | `s.DataLabels(n).Text` |
|---|---:|---:|---:|---:|
| Pie | 4 | 4 | 4 | 4 |
| Pie of Pie | 5 | 7 | **error 1004** | **error 1004** |

**Expected:** both indexed calls should give the fifth label, 7. No label is hidden. DNA Calc [counts “Other” as an extra point](../../architecture/OBJECT_MODEL.md#L1380-L1383) and specifies [one label per point](../../../crates/calc-host/src/automation/chart_labels.rs#L427-L438). Microsoft documents [Item](https://learn.microsoft.com/en-us/office/vba/api/excel.datalabels.item) and [Series.DataLabels](https://learn.microsoft.com/en-us/office/vba/api/excel.series.datalabels) as accessors by label number. The [recording](../../../crates/calc-host-vba/tests/fixtures/chart-kinds/excel.tsv#L464-L469) counts five points for four values. It did not exercise these two calls on “Other”.

Reproduced on clean isolated master `2c1d3a83c4560f2de4181ccfbe1889797fcb1058`, Linux, automatic calculation, en-US, interpreter and JIT. With three, four and six values, plain pies agreed for every label. Both split kinds refused only the extra label in all 24 runs across both engines, before and after XLSX reopen. No live Excel test.

## Where the counts differ

[`Count` and `Points(i)`](../../../crates/calc-host/src/automation/chart_points.rs#L521-L530) include the extra point. [Both indexed label calls](../../../crates/calc-host/src/automation/chart_labels.rs#L203-L230) validate against the number of source values instead. Check enumeration as well. The existing [dc-oxh8w.29 test](../../../crates/calc-host/tests/automation.rs#L13262-L13290) covers ordinary series. The two known differences for “Other” in `chart-kinds/known.txt` concern the percentage, which the case leaves off. I found no earlier report about the index.
