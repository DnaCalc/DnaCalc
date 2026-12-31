# A sparkline plots a count the filter hid

Filter 97 out of the counts 8, 97, 19 and 23. The visible counts rise from 8 to 23. **The sparkline still peaks at 97 and drops to 19**, even with hidden data turned off. Print Preview gets the same four points. Hiding the row by hand gives the rising line.

## One column and no dates

1. Put `Count` in A1 and 8, 97, 19 and 23 in A2:A5. Put `=SUBTOTAL(109,A2:A5)` in D1. Insert a line sparkline in F1 with data A2:A5. Leave the option to show hidden data off.
2. Filter A1:A5 to show 8, 19 and 23. Undo, redo, save as XLSX and reopen.
3. For comparison, start again without a filter and hide row 3 by hand.

| Route | Hidden rows | D1 | Points in F1 | Maximum |
|---|---|---:|---|---:|
| Before hiding or after Undo | None | 147 | 8, 97, 19, 23 | 97 |
| Hide row 3, also the expected result for the filter | 3 | 50 | 8, 19, 23 | 23 |
| Filter, Redo or reopen filtered | 3 | 50 | 8, 97, 19, 23 | 97 |

[Microsoft's XLSX definition](https://learn.microsoft.com/en-us/openspecs/office_standards/ms-xlsx/331c1ecb-e49d-4cd0-843d-3ae189dc8a88) says `displayHidden` defaults to false: “Data in hidden cells are not plotted for the sparklines in this sparkline group.” DNA Calc [treats row 3 as hidden in both cases](../../../crates/calc-doc-model/src/definitions.rs#L1060-L1074) and [promises to omit hidden points](../../../crates/calc-host/src/sparklines.rs#L1-L6). I tested DNA Calc, not live Excel.

## Reproduce on a clean build

Run from the DnaCalc root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh sparkline_after_filter target/sparkline-review
```

The [case](cases/entry.rs#L2100-L2166) uses Classic's [Insert Sparklines](../../../apps/dna-kit/src/dialogs/sparklines.rs#L85) and [filter](../../../crates/calc-skin-host/src/batch.rs#L2466) changes. It checks the sheet's hidden rows, calculated subtotal, hidden-data option and agreement between the cell and Print Preview through Undo, Redo and reopening with rebuild. The [final comparison](cases/entry.rs#L2178-L2185) fails on clean isolated `4c6ce7acaa25d8d3218ac0cc559089b64f1d3226`, Linux x86-64, Automatic. The grid's [image function](../../../apps/dna-grid/src/sparkline.rs#L117-L137) drew four vertices instead of three, with the second at the top of the plot.

In 32 more trials, a site filter in A1:A5 hid one row across two series in B2:C5. Changed a hidden count to 113, turned plotting hidden data on and off and cleared the filter. With the row filtered and plotting hidden data off, all 4,608 readings kept the hidden point. In 4,464 the axis limits also differed. Compared one cell, both cells and Print Preview, lines and columns, shared and individual limits, Undo, Redo and reopening. In 128 files the filter criteria, hidden rows, data, references and group options all agreed with the edits.

## Why the filter matters

The [filter records its rows separately](../../../crates/calc-doc-model/src/definitions.rs#L1052-L1064). The [sparkline reader](../../../crates/calc-host/src/sparklines.rs#L267-L284) consults only the row and column settings. In the reopened filtered files the filter listed the missing row but its manual hidden flag was off. The sparkline already included the extra point before drawing or scaling. The same reader supplies the dates. Check collapsed outlines separately. The [date shift after a manual hide](sparkline-dates.md) occurs even when the count itself disappears correctly.
