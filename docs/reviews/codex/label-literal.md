# Appending a category to a chart label turns literal text into a live amount

**Open · 2026-12-29 · DNA Calc**

A macro writes `Net [VALUE]: ` as plain text, then appends the region. The chart now says `Net 47: East`. The workbook saves a link to the amount where there was plain text, even though the macro asked for the region only. Changing the amount to 19 changes the label again.

## Reproduce

1. Make a column chart of A1:B3 with headings Region and Amount, then East, 47 and West, 11. Turn on data labels.
2. Set the first `DataLabel.Text` to `Net [VALUE]: `, then call `InsertChartField msoChartFieldCategoryName` on its text range.
3. Read the label before and after that call. Save as XLSX, reopen, read again, then change B2 to 19 and read again.

Run the [two macros](cases/label-literal.txt) from the DnaCalc root with Bash, Rust and jq:

```sh
bash docs/reviews/codex/cases/macros.sh label-literal
```

Clean isolated master `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux, en-US, automatic calculation. Both interpreter and JIT requests gave these results:

| Step | Expected | Actual |
|---|---|---|
| Plain text | `Net [VALUE]: ` | `Net [VALUE]: ` |
| Append the category | `Net [VALUE]: East` | `Net 47: East` |
| Reopen | `Net [VALUE]: East` | `Net 47: East` |
| Edit B2 | `Net [VALUE]: East` | `Net 19: East` |

**Why:** the [object model](../../architecture/OBJECT_MODEL.md#L1363-L1366) adds a field to the label's own text. The [recorded example](../../../crates/calc-host-vba/tests/fixtures/chart-labels/excel.tsv#L37-L40) retains the text `Own text` around inserted fields. Here the only inserted field is the category. The `[USD]` control kept the original text. Without inserting a field, `[VALUE]` also stayed literal across the save and edit. No live Excel test or claim about Excel's treatment of brackets.

To inspect the workbook, set `DNACALC_ANSWERS` to an existing absolute output folder and `DNACALC_SAVED` to `labels.xlsx` for the command. `xl/charts/dnaChart.xml` has **two** `a:fld` elements, `VALUE` and `CATEGORYNAME`. The saved file rendered by `calc_chart_render::chart_svg` contains `Net 47: East`.

## Where to look

`crates/calc-host/src/automation/chart_labels.rs:399–410` inserts a bracketed name into plain text and sets one flag for the label. The likely problem is that the model (`crates/calc-doc-model/src/chart.rs:111–120`) no longer distinguishes the original brackets from the inserted ones. `crates/calc-doc/src/save/chart/font.rs:55–86` finds fields by spelling when saving.

Check the substitutions at `crates/calc-host/src/automation/chart_labels.rs:309–320` and `crates/calc-chart-render/src/svg.rs:4599–4611` too. In the neighbouring test a series called `Net [VALUE]` kept its name with `ShowSeriesName` but became `Net 47` when a single series-name field supplied the same text. Found while reviewing `aba02fe5a`. No prior report found in either tracker or review index.
