# A reopened table still knows its sort order but a macro cannot use it

**Open · 2026-12-29 · DNA Calc**

After a sales table is saved and reopened, a macro that sorts it again gets error 1004. The item with one sale stays above the item with five. `ListObject.Sort.SortFields.Count` reports zero even though the file and the reopened workbook model both have the sort key.

## Reproduce

1. Make a table at B3:C6. Give it headings Part and Sold, with rows nut 2, bolt 8 and cap 5.
2. Add Sold as the only sort key, descending by value. Apply it. The first row is now bolt 8.
3. Save as XLSX, close and open. Look the table up again. Read `t.Sort.SortFields.Count`, change C4 from 8 to 1, and run `t.Sort.Apply`. Read the error and the top row.

From the DnaCalc root with Bash, Rust and jq, run the [case and control](cases/table-sort-key.txt):

```sh
bash docs/reviews/codex/cases/macros.sh table-sort-key
```

Tested on clean isolated master `851ef0fbfc8b7cbb0b7ce92c2027ffa5a2e23222`, Linux, en-US, automatic calculation. Interpreter and JIT requests agreed.

| Path | Fields after looking up the table | Apply error | First row |
|---|---:|---:|---|
| Same session, no close | 1 | 0 | cap 5 |
| Open the saved table | 0 | 1004 | bolt 1 |
| Expected after opening | 1 | 0 | cap 5 |

**Why:** Microsoft says [table sort criteria are saved for reapplication on opening](https://support.microsoft.com/en-us/excel/reapply-a-filter-and-sort-or-clear-a-filter). [ListObject.Sort](https://learn.microsoft.com/en-us/office/vba/api/excel.listobject.sort) gets the table's sort columns and order. [SortFields](https://learn.microsoft.com/en-us/office/vba/api/excel.sort.sortfields) is the collection of those fields. This case uses a table, not an ordinary worksheet range. No live Excel run.

Set `DNACALC_ANSWERS` to an existing absolute output folder and `DNACALC_SAVED` to `sort.xlsx` to keep the macro's file. `xl/tables/dnaTable.xml` has `sortState` over B4:C6 and `sortCondition descending="1" ref="C4:C6"`. Opening those same bytes in `HostSession` gave `table.sorted = [(1, true)]`, the second column descending. Setting C4 to 1 and dispatching the edits from `prepare_filter_reapply` at C3 put cap 5 first, then nut 2 and bolt 1. Undo and Redo restored both orders.

## Where to look

`crates/calc-doc/src/load/tables.rs:177–182` reads the saved key. `crates/calc-host/src/filter.rs:319–344` reapplies it. In `crates/calc-host/src/automation/sort_object.rs:109–119,162–165,270–273` the macro reads a separate collection keyed by workbook, sheet and sort owner. A missing entry returns the default. `Sort.Apply` refuses an empty key list at lines 429–434. The likely gap is initializing this collection for a table read from a file.

Two keys, a second open after an unrelated edit and an inserted row above the reopened table also exposed zero fields. Check `t.AutoFilter.Sort` too. The known worksheet `AutoFilter.ApplyFilter` discrepancy in `filters-and-sheets/known.txt` uses another command and no table. Found while reviewing `c25635f5f` and `71d07fa98`. No duplicate found in either tracker or the review files.
