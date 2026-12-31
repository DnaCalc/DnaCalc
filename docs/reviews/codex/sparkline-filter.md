# Sparklines still plot filtered and collapsed counts

Filter 97 out of the counts 8, 97, 19 and 23. The visible counts rise from 8 to 23. **The sparkline still peaks at 97 and drops to 19**, even with hidden data turned off. Print Preview gets the same four points. Hiding the row by hand gives the rising line.

## One column and no dates

1. Put `Count` in A1 and 8, 97, 19 and 23 in A2:A5. Put `=SUBTOTAL(109,A2:A5)` in D1. Insert a line sparkline in F1 with data A2:A5. Leave the option to show hidden data off.
2. Filter A1:A5 to show 8, 19 and 23. Undo, redo, save as XLSX and reopen.
3. Start again without a filter. Group row 3 and collapse it. Compare with hiding row 3 by hand.

| Route | Hidden rows | D1 | Points in F1 | Maximum |
|---|---|---:|---|---:|
| Before hiding or after Undo | None | 147 | 8, 97, 19, 23 | 97 |
| Hide row 3, also the expected result for the other two routes | 3 | 50 | 8, 19, 23 | 23 |
| Filter or collapse, including after Redo and reopening | 3 | 50 | 8, 97, 19, 23 | 97 |

[Microsoft's XLSX definition](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-xlsx/331c1ecb-e49d-4cd0-843d-3ae189dc8a88) says `displayHidden` defaults to false: “Data in hidden cells are not plotted for the sparklines in this sparkline group.” DNA Calc [treats row 3 as hidden in all three cases](../../../crates/calc-doc-model/src/definitions.rs#L1060-L1074) and [promises to omit hidden points](../../../crates/calc-host/src/sparklines.rs#L1-L6). I tested DNA Calc, not live Excel.

## Reproduce on a clean build

Run from the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh sparkline_after_filter target/sparkline-review
bash docs/reviews/codex/cases/entry.sh sparkline_after_collapse target/sparkline-review
```

The [cases](cases/entry.rs#L2100-L2173) use Classic's [Insert Sparklines](../../../apps/dna-kit/src/dialogs/sparklines.rs#L85), [filter](../../../crates/calc-skin-host/src/batch.rs#L2466) and [outline](../../../crates/calc-skin-host/src/batch.rs#L1889-L1905) changes. They check the sheet's hidden rows, calculated subtotal, hidden-data option and agreement between the cell and Print Preview through Undo, Redo and reopening with rebuild. Both [final comparisons](cases/entry.rs#L2185-L2198) fail on clean isolated `09dd44037256fe909ad8e7305f6131a146c5e8dd`, Linux x86-64, Automatic. On `4c6ce7aca` the grid's [image function](../../../apps/dna-grid/src/sparkline.rs#L117-L137) drew four vertices after filtering instead of three, with the second at the top of the plot.

In 32 more trials, a site filter in A1:A5 hid one row across two series in B2:C5. Changed a hidden count to 113, turned plotting hidden data on and off and cleared the filter. With the row filtered and plotting hidden data off, all 4,608 readings kept the hidden point. In 4,464 the axis limits also differed. Compared one cell, both cells and Print Preview, lines and columns, shared and individual limits, Undo, Redo and reopening. In 128 files the filter criteria, hidden rows, data, references and group options all agreed with the edits.

## A regular chart drops the hidden points

I grouped the counts 97 and 13 in a list of 5, 97, 13, 23, 11, 41. With those rows collapsed, the regular chart plotted 5, 23, 11, 41 and SUBTOTAL 109 gave 80. The sparkline kept all six.

The 80 trials included columns, both summary directions, the outline level buttons, a range or table filter over the grouped rows, and hiding by hand without collapsing. Across 4,864 states the regular chart, its print version, the totals and sheet visibility agreed with the edits. In 2,112 states the sparkline and its print version kept hidden points. All 16 manual controls worked. The 512 saved files had the expected hidden flags, groups, ranges and regular chart points.

The [filter records its rows separately](../../../crates/calc-doc-model/src/definitions.rs#L1052-L1064). [Collapse sets a flag on the summary band](../../../crates/calc-host/src/outline.rs#L245-L256). The [regular chart](../../../crates/calc-host/src/chart.rs#L1655-L1658) reads the resulting visibility. The [sparkline reader](../../../crates/calc-host/src/sparklines.rs#L267-L284) consults only the manual hidden flag. It includes the extra points before drawing or scaling. The [date shift after a manual hide](sparkline-dates.md) occurs even when the count itself disappears correctly.
