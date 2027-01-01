# Reopening changes which rows a new table shows

**DNA Calc loses the range you selected for a filter when it saves an XLSX file.** In a list with two sightings, making the list a table shows both counts and gives 40. Save and reopen before making the same table and one count stays hidden. The subtotal stays at 11.

## The same command on each side of Save and Open

1. Enter `Site` and `Birds` in A1:B1, Hill and 11 in A2:B2, Pine and 29 in A3:B3. Put `=SUBTOTAL(109,B2:B3)` in D1.
2. Select **A1:B2** and turn on Filter. The Site list includes Pine from the row below. Choose Hill alone. Row 3 disappears and D1 gives 11.
3. Save as XLSX. Make A1:B3 a table with headers. Compare with making that table after opening the saved file. Repeat from the start, this time selecting A1:B3 for the filter.

| Original filter selection | Table made without closing | Table made after reopening |
|---|---|---|
| A1:B2 | Both sites, 40 | **Hill only, 11** |
| A1:B3 | Hill only, 11 | Hill only, 11 |

Making a table over **A1:B2** instead exposes the same loss. With the shorter filter selection DNA Calc accepts the table before closing, then refuses it after reopening and asks to remove AutoFilters. With the longer selection it refuses both times.

## Two different selections produce identical files

The [filter](../../../crates/calc-host/src/filter.rs#L763-L767) reaches the next row when you choose Hill. It remembers that one row came from below the original selection. [Create Table](../../../crates/calc-host/src/tables.rs#L1102-L1118) uses that original selection to decide whether to inherit the criterion. This is the distinction restored by [table-over-shorter-filter](../findings.tsv#L318) and preserved through [row edits](../../../crates/calc-doc-model/src/structural.rs#L697-L705). Saving should preserve it too. The subtotal correctly adds the visible counts in both runs. It is the choice of visible rows that changes.

The two files saved in step 3 were byte for byte identical. The [writer](../../../crates/calc-doc/src/save/filter.rs#L80-L90) records `ref="A1:B3"` and [the hidden row](../../../crates/calc-doc/src/save/filter.rs#L263-L269) in both. The [reader](../../../crates/calc-doc/src/load/filter.rs#L150-L165) starts from that range with [zero extra rows](../../../crates/calc-doc-model/src/filter.rs#L182-L201). After making the longer table and saving again, only the reopened route writes the Hill criterion into the table, row 3 as hidden and 11 for D1.

The [recorded rule](../../../crates/calc-host/tests/fixtures/engine/STATEMENTS.md#L105) covers making a table over a longer list. I found no recording with Save and Open in between. This is a loss of information within DNA Calc. I have not established whether Excel for Windows also loses it.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh saved_filter_range target/saved-filter-review
```

The [case](cases/entry.rs#L2442-L2497) reads the Site choices, hidden rows and calculated D1 through Classic's workbook port. Undo, Redo and reopening the finished table repeat each result. The final comparison fails for the shorter selection on clean isolated master `935730e3e3d86f613a41786a778c5cf58b57b936`, Linux x86-64, Automatic. No browser or live Excel run.

I repeated this with ordinary Save, with and without a rebuild, from blank and previously saved sheets, also editing the hidden count to 31. All 16 pairs of initial selections produced identical files. The edit gave 42 versus 11. I checked the criteria, counts, formulas and rows in 96 files.

With four sightings I also inserted and deleted rows inside and below the original selection. In 128 pairs, reopening first changed 32 subtotals and caused 32 extra refusals. The other 64 pairs used the full selection from the start and agreed. In all 32 pairs with different subtotals, only the worksheet and table XML differed after conversion. I checked 384 files, including 160 tables.
