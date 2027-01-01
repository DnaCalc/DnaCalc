# Identical columns give different averages in the Total Row

**With Set precision as displayed on, choosing Average for two identical columns gives 12.5 and 13.** A formula comparing them gives FALSE, even after saving, reopening and rebuilding the calculation. The difference appeared with the [January 1 repair to new Total Rows](https://github.com/DnaCalc/DnaCalc/commit/5a0618f67c2d1f8a7f37bb256b650b9f32d6e51a).

## Both menus say Average

1. In a new workbook turn on Set precision as displayed. Enter North and South in A1:B1, 11 in both cells of row 2 and 14 in both cells of row 3.
2. Make A1:B3 a table with headers. Give A2:B3 the number format `0`.
3. Show the Total Row. A4 starts with a label and B4 with a sum. Choose Average from the arrow in A4, then from the arrow in B4.
4. Enter `=A4=B4` in D1. A4 has General and gives **12.5**. B4 has `0` and gives **13**. D1 gives **FALSE**. Reopen the XLSX file and recalculate. All three results persist.

The unrounded average is 12.5 in both columns. The [existing test based on Excel](../../../crates/calc-host/tests/table_edits.rs#L842-L856) says a total chosen later also takes its column's number format. Both cells should therefore use `0` and give 13 with this option on. The [register](../findings.tsv) entry `totals-row-formats` covers which cells get a format **when the row first appears**. That part works. The difference starts when the user chooses a function later.

## The menu enters a formula instead of using the table command

The table [starts with a sum in the last column](../../../crates/calc-host/src/tables.rs#L665-L676). Only [cells with a function](../../../crates/calc-host/src/tables.rs#L694-L708) inherit a format then. The [table command used in the test](../../../crates/calc-host/src/tables.rs#L2021-L2034) also applies it when assigning a function later.

The likely gap is in Classic's other route. Classic gets [the menu formulas](../../../crates/calc-skin-host/src/query.rs#L157-L162) and [enters the selected formula](../../../apps/dna-grid/src/column_entries.rs#L324-L335) as a [cell edit](../../../apps/dna-grid/src/column_entries.rs#L369-L379). The [workbook](../../../crates/calc-skin-host/src/batch.rs#L3492-L3497) then [recognizes and remembers the function](../../../crates/calc-host/src/tables.rs#L2948-L2991) without assigning a format. A middle column that started blank fails too. Sum and Count also miss the format, though their numbers did not change in these examples.

## Run the case

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh matching_averages target/matching-averages-review
```

The [case](cases/entry.rs#L2899-L2949) uses the menu query and workbook edits that Classic sends. It checks the selected functions, formats and calculated values, including D1. It passed on `4b7a232a7` with 13, 13 and TRUE. It failed on clean Linux x86-64 builds of `009d0fbfd` and `33be529449944f3c24bd33bb1cffe8d92d48d369`. No browser or live Excel run.

In 256 further trials per build I compared the menu with the table command, before and after reopening. I varied the column, the precision option, Average, Sum and Count, and formats General, `0`, `0.00` and `0%`. Undo restored the starting state and Redo repeated the choice. On the earlier build all choices kept the column format. On the newer builds **72 of 128 menu choices** missed it, always in the first or middle column. In 12 the number itself differed, all averages with displayed precision on. All 128 direct commands worked. Hiding and showing the Total Row restored the format in every affected trial, with the same formula and inputs.
