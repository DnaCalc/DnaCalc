# Identical columns give different averages in the Total Row

**With Set precision as displayed on, choosing Average for two identical columns gives 12.5 and 13.** A formula comparing them gives FALSE, even after saving, reopening and rebuilding the calculation. The difference appeared with the [January 1 repair to new Total Rows](https://github.com/DnaCalc/DnaCalc/commit/5a0618f67c2d1f8a7f37bb256b650b9f32d6e51a).

## Both menus say Average

1. In a new workbook turn on Set precision as displayed. Enter North and South in A1:B1, 11 in both cells of row 2 and 14 in both cells of row 3.
2. Make A1:B3 a table with headers. Give A2:B3 the number format `0`.
3. Show the Total Row. A4 starts with a label and B4 with a sum. Choose Average from the arrow in A4, then from the arrow in B4.
4. Enter `=A4=B4` in D1. A4 has General and gives **12.5**. B4 has `0` and gives **13**. D1 gives **FALSE**. Reopen the XLSX file and recalculate. All three results persist.

The unrounded average is 12.5 in both columns. The [test based on Excel](../../../crates/calc-host/tests/table_edits.rs#L842-L861) says a total chosen later takes its column's number format, except for counts. Both averages should therefore use `0` and give 13 with this option on. The [register](../findings.tsv) entry `totals-row-formats` covers which cells get a format **when the row first appears**. That part works. The difference starts when the user chooses a function later.

## Count gives zero for two observations

With Set precision as displayed on, put North, 11000 and 14000 in A1:A3. Make this one column a table with a header. Format A2:A3 as `0,` to show whole thousands. Turn on the Total Row and change Sum to Count using the arrow in A4.

**A4 gives 0, even after saving and reopening.** Hide the Total Row and show it again. A4 now gives **2**. Both times the arrow says Count and the formula bar shows `=SUBTOTAL(103,[North])`. Only the first count uses the sum's format, which rounds two to zero. With displayed precision off the number stays 2, even when the format hides it.

The [January 1 repair](https://github.com/DnaCalc/DnaCalc/commit/9d84a12c17b7f5165f05cc07c0b9eddb1a44ed57) makes the table command and the recreated row use General. It leaves the menu unchanged. The [Windows Excel observation](../../../crates/calc-host/src/tables.rs#L666-L675) covers Count. DNA Calc assumes the same rule for Count Numbers. The two routes disagree for both, without needing to assume how Excel would round this particular count.

## The menu enters a formula instead of using the table command

The table [starts with a sum in the last column](../../../crates/calc-host/src/tables.rs#L677-L688). When [creating the row](../../../crates/calc-host/src/tables.rs#L707-L720), the workbook assigns the column format to totals other than counts. The [table command](../../../crates/calc-host/src/tables.rs#L2035-L2049) also changes between General and the column format when a user changes the function.

Classic gets [the menu formulas](../../../crates/calc-skin-host/src/query.rs#L157-L162) and [enters the selected formula](../../../apps/dna-grid/src/column_entries.rs#L324-L335) as a [cell edit](../../../apps/dna-grid/src/column_entries.rs#L369-L379). The [workbook](../../../crates/calc-skin-host/src/batch.rs#L3492-L3497) then [recognizes and remembers the function](../../../crates/calc-host/src/tables.rs#L2965-L3009) without changing the format. A blank middle cell keeps General when it needs the column format. A sum changed to Count keeps the column format when it needs General.

## Run the cases

From the repository root with Bash, jq and Rust 1.94.1:

```sh
bash docs/reviews/codex/cases/entry.sh matching_averages target/matching-averages-review
bash docs/reviews/codex/cases/entry.sh count_after_sum target/matching-averages-review
```

The [average case](cases/entry.rs#L2899-L2949) and [count case](cases/entry.rs#L3345-L3394) use the menu query and workbook edits that Classic sends. Both failed their final comparisons on clean Linux x86-64 builds of `bcb661bf9` and `7862f2cfe43ebe2fb82415835810cce9bab9c730`. No browser or live Excel run.

The average case passed on `4b7a232a7` with 13, 13 and TRUE. It failed on `009d0fbfd` and `33be52944`. In 256 trials per build I varied the column, precision, reopening first, Average, Sum and Count, and General, `0`, `0.00` and `0%`. On the two newer builds 72 of 128 menu choices differed from the column format. **24 were correct** because Count needs General. The other 48 were averages and sums. Twelve averages changed value. In the last column 12 choices of Count wrongly kept the format. The table command also kept it for 36 counts before the repair.

In 256 separate trials per build I compared Count and Count Numbers in two columns, using numeric or mixed data, with `0,` in place of `0`. On `60257dfb0` the menu gave eight wrong numbers and the command gave 16. On `bcb661bf9` all 128 commands worked. Of 128 menu choices **48 retained the wrong format and eight saved zero**: four counts and four numeric counts. Undo restored the starting state. Redo, full calculation and reopening repeated the result. Recreating the row corrected every affected count.

I checked the table functions, inputs, formulas, formats and saved results in 1,024 XLSX files. In all eight affected pairs on the repaired build, only the worksheet and styles differed between menu and command. The wrong values were in B4 and a formula reading B4. A separate COUNT or COUNTA of the same column always agreed with the observations.
