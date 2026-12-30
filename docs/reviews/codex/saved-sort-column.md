# Sorting a table by Sold can save Part as the sort column

**Open · 2026-12-30 · DNA Calc**

When the rows already happen to be in the requested order, Classic can leave the **previous column** in the saved sort. After the figures change, the workbook sorts by part name instead of sales. A formula reading the first sale gives 30 instead of 20.

## Two ways to save the same table

1. Make A1:B3 a table headed Part and Sold with Bolt 20 and Axle 10. Put `=B2` in E5.
2. Sort ascending by Part, then ascending by Sold as the **only** key. In a second workbook skip the first sort. Both show Axle 10 above Bolt 20.
3. Save as XLSX and reopen. Read the saved sort column. Change B2 to 30 and reapply the saved sort through the workbook command path.

| Classic sorts | `sortCondition` in `xl/tables/dnaTable.xml` | First row after reapplying | E5 |
|---|---|---|---:|
| Sold | `B2:B3` | Bolt 20 | 20 |
| Part, then Sold | **`A2:A3`** | Axle 30 | **30** |

**Expected:** both files should name B2:B3. The [workbook records the last plain sort](../../../crates/calc-host/src/actions.rs#L3278-L3291) and [the project tests replacing the previous order](../../../crates/calc-host/tests/round_trip.rs#L24447-L24466). [Microsoft documents saving table sort criteria](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter). I did not run Excel. Applying the second sort through `WorkbookCommand::SortRows` stored Sold even when neither row moved.

## Run the comparison

```sh
bash docs/reviews/codex/cases/entry.sh saved_sort_column
```

The [case](cases/entry.rs#L1051-L1076) uses the [Classic Sort request](../../../apps/dna-kit/src/sort_dialog.rs#L87-L93) without a browser, then reads the saved table and applies [the host's prepared edits](../../../crates/calc-host/src/filter.rs#L319-L344) directly. It does not use [Classic Reapply](reapply-sales.md) or [VBA SortFields](table-sort-key.md). The file is already wrong before reapplying. Reproduced on clean isolated master `2bba8acff03a48263a7ccfde45d34d29d8ed648e`, Linux x86-64, Rust 1.94.1, default new workbook, automatic calculation, no randomness.

Of 64 trials, all 16 Classic sorts that moved no row left a wrong key: eight retained Part and eight retained no key. All 16 Classic sorts that moved rows and all 32 direct commands recorded Sold. Checked Manual and automatic, with and without an all-matching filter and with and without reopening before changing 10 to 30. Inspected the table XML in all 32 intermediate saves. The four old keys and four missing keys there matched the reopened models. No matching report found in either tracker or the review files.

**Hypothesis:** [SortRows lists the selected cells](../../../crates/calc-skin-host/src/batch.rs#L3176-L3205) but does not add the sheet to [the comparison of table definitions](../../../crates/calc-skin-host/src/batch.rs#L3509-L3521). With no cells changed, [the port can return success without committing](../../../crates/calc-skin-host/src/lib.rs#L1756-L1762). The revision stayed at 3 instead of advancing to 4 in the two-sort example. Check changing direction when all the amounts tie as well.
