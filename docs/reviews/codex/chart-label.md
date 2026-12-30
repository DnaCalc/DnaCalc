# A chart of sales reopens labelled Costs

**Open · 2026-12-30 · DNA Calc**

Link a chart title and its value axis to the same heading, one before inserting a row and the other after. The second title picks up **Costs** from the row below. The chart still plots the same two amounts. Changing the heading to Revenue updates only the first title, even after saving and reopening.

## Swap which title gets linked last

Run the [paired cases](cases/chart-label.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh chart-label
```

1. Put Sales in Results!A1 and Costs in Results!A2. Make a column chart of East 12 and West 37 on Data. Enable its title and value axis title. Save an XLSM copy and reopen it.
2. Set one title's `Formula` to `=Results!$A$1`. Insert row 1 on Results. Set the other title's `Formula` to `=Results!$A$2`. Read back the second link and both titles.
3. Change Results!A2 to Revenue, rebuild, save another XLSM copy and reopen. Read both titles again. Repeat with the order reversed.

| Linked last | Second link returned | Chart / axis immediately | Chart / axis on reopen |
|---|---|---|---|
| Expected in either order | `=Results!$A$2` | Sales / Sales | Revenue / Revenue |
| Chart title | `=Results!$A$3` | **Costs** / Sales | **Costs** / Revenue |
| Axis title | `=Results!$A$3` | Sales / **Costs** | Revenue / **Costs** |

The [object model](../../architecture/OBJECT_MODEL.md#L508-L518) specifies that both titles show the linked cell's current text. The [axis test](../../../crates/calc-host-vba/tests/fixtures/ordinary-macros/chart_elements.txt#L122-L126) checks insertion **after** linking. Here the first link follows Sales to A2. No rows move after the second assignment.

Both interpreter and JIT requests gave the table on clean isolated master `c9239e7d044048ac07627ba47474ea29cbfec377`, Linux x86-64, Rust 1.94.1, en-US, default calculation. The command reports four differences. Synthetic data, no random inputs or Excel run.

## The saved chart points to two different cells

Set `DNACALC_ANSWERS` to an existing absolute directory and `DNACALC_SAVED` to `title.xlsm` or `axis.xlsm` for the command. In both files `xl/worksheets/sheet2.xml` and `xl/sharedStrings.xml` give A2 = Revenue and A3 = Costs. In `xl/charts/dnaChart.xml` the chart and `valAx` title formulas are A3 and A2 in `title.xlsm`, A2 and A3 in `axis.xlsm`, all on Results. Both text caches still say Sales. The series still reads Data!B2:B3, with 12 and 37.

In 64 further comparisons per backend, all 16 linking a loaded chart after the edit failed. All 48 controls worked: link before editing, reopen between editing and linking, or use a chart made in the same session. Tried row and column insertion and deletion on the chart's sheet and another sheet. Unlike the [text box](box-amount.md), the chart kept the wrong cross-sheet link on reopen. I found no prior report in the trackers or reviews.

**Hypothesis:** the [title setter](../../../crates/calc-host/src/automation/chart_elements.rs#L767-L784) gives the [stored chart](../../../crates/calc-host/src/automation/chart_parts.rs#L272-L284) an address from the current sheet. The [reader](../../../crates/calc-host/src/automation/report_draw.rs#L266-L281) then [moves every formula](../../../crates/calc-host/src/chart.rs#L1604-L1616) through the earlier edits, including [both titles](../../../crates/calc-doc-model/src/chart.rs#L540-L543). The [chart writer](../../../crates/calc-doc/src/save/chart.rs#L1026-L1065) also applies the edits after writing the new formulas. Compare the [series command](../../../crates/calc-host/src/chart.rs#L2141-L2145), which asks for a save and reopen in this situation.
