# Reapply leaves 30 above 20 in a table sorted smallest first

**Open · 2026-12-30 · DNA Calc**

The table remembers the right column and direction. Change one amount and use Reapply in Classic. The rows stay put, so a report reading the first amount gives **30 instead of 20**. It still gives 30 after Calculate, save and reopen.

## Two parts

1. Create a table at A1:B3 headed Part and Sold, with Bolt 20 and Axle 10. In E5 enter `=B2`.
2. Sort by Sold ascending. Axle comes first, E5 gives 10 and the table remembers Sold ascending.
3. Change B2 to 30. With B1 selected, use Reapply. Calculate.

| Route | First | Second | E5 |
|---|---|---|---:|
| Apply the edits prepared by the workbook for Reapply | Bolt 20 | Axle 30 | 20 |
| Classic workbook port, Reapply | Axle 30 | Bolt 20 | **30** |

**Expected:** the two rows still show, so sort both by Sold again. [The project test](../../../crates/calc-host/tests/rules_edits.rs#L482-L510) checks that Reapply repeats the table sort. [Microsoft documents Reapply](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter) and the saved sort criteria of a table. I did not run Excel.

## Run the comparison

```sh
bash docs/reviews/codex/cases/entry.sh reapply_sales
```

The [case](cases/entry.rs#L993-L1048) uses [the grid request](../../../apps/dna-skin-runtime/src/edits/cells.rs#L60) without a browser. It checks the sort column and direction before and after the edit and compares the calculated bits in E5. On clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, default new workbook, automatic calculation, no random input, only the Classic result fails.

In 48 paired trials **with the correct key verified**, all 48 Classic requests left 30 and all 48 direct applications gave 20. Saved each as XLSX, reopened and calculated again. The same differences remained. Tried Manual and automatic, with and without a reopen before the edit, no filter condition and a condition accepting both parts, with and without an earlier sort by Part. Excluded 16 more pairs with an incorrect or missing key. This case needs no macro, missing key or file round trip, unlike [the macro case](table-sort-key.md). No matching report found in either tracker or the review files.

**With an active filter:** include Cap 40 as a third row. After sorting, filter Part to Axle and Bolt. Change 10 to 30 and reapply. The host prepared four edits but the preview reported no writes and no properties. The revision stayed at 5 and E5 stayed at 30. Change the hidden Cap to Axle before reapplying and the preview reports one changed property. The revision advances from 6 to 7, the row shows and E5 gives 20. Both results repeated without requesting a preview first.

**Hypothesis:** [Reapply prepares the sort](../../../crates/calc-host/src/filter.rs#L319-L344), but [the batch records only the filter sheet](../../../crates/calc-skin-host/src/batch.rs#L2424-L2436). [The preview](../../../crates/calc-skin-host/src/batch.rs#L3509-L3557) looks for changed filter definitions there and looks for changed cells only in the listed areas. When only the row order changes it can [report nothing](../../../crates/calc-skin/src/workbook.rs#L3455-L3464), so [commit returns without applying the edits](../../../crates/calc-skin-host/src/lib.rs#L1756-L1762). Check multi-column sorts as well.
