# Pointing at B2 makes a formula read A2

**Classic selects B2 but inserts a reference to the first column.** The headings are `Count` and `Count `, with one space at the end of the second. The error can affect every row without changing the total. Saving, reopening and calculating in full keep the wrong reference.

Type `=B2` or `=[@[Count ]]` in C2 instead. The extra brackets around the heading keep its space. Both forms followed B in the tests.

## One edit reveals the wrong column

1. Put `Count`, `Count ` and `Seen` in A1:C1. Put 11 in both A2 and B2. Make A1:C2 a table called `Birds` with headers. Leave **Use Table Names in Formulas** on, the [default](../../../apps/dna-grid/src/preferences.rs#L14-L24).
2. In C2 type `=`, press Left once to point at B2 and accept. The draft is `=[@Count ]`. C2 shows 11. Outside the table put `=SUM(Birds[[Count ]])` in F1 as a check on B2.
3. Change only A2 to 29. C2 changes to **29** while F1 stays 11. Undo restores 11 and Redo brings back 29.
4. Change B2 to 47. Save as XLSX, reopen and calculate in full. F1 shows **47**. C2 still shows **29**.

The same thing happens with a space at the **start** of the second heading. Changing that heading to `Other` or using the cell address makes C2 stay at 11 and then follow B2 to 47. The editor receives both distinct headings from the table inventory. No rename, resize or change to a total row is needed.

## Two wrong rows can still add up

Reading the [whole-column repair](https://github.com/DnaCalc/DnaCalc/commit/b0c3cb420e7aa9bafe7ca4f4d8fb03c5d7e6a4ac) suggested checking a reference within the same row. I gave [TLC](cases/PointColumn.tla) the hypothesis that the short form would read A for either heading. **TLC chose the counts and the edit before I tried them on the worksheet.** It did not infer the parsing rule from Rust.

For the `Balanced` counterexample put 11 and 29 down A, 29 and 11 down B. Make the table cover A1:C3. Point at B2 from C2 as before. Classic fills C3 too.

| Action | Intended B2:B3 | Actual C2:C3 | Sum of B | Sum of C |
|---|---|---|---:|---:|
| Enter the formula | 29, 11 | **11, 29** | 40 | 40 |
| Change only A2 to 29 | 29, 11 | **29, 29** | 40 | **58** |
| Undo | 29, 11 | **11, 29** | 40 | 40 |
| Redo, save, reopen and recalculate | 29, 11 | **29, 29** | 40 | **58** |

`Balanced` fails on entry. `Independent` asks a different question: if every row initially agrees, can changing the **other** column break that agreement? TLC started all four inputs at 11 and changed A2 to 29. The worksheet reproduced its prediction: C rose from 22 to 40 while B stayed at 22. `Exact` simply checks the pair at every step. All three properties and completion passed in 3,264 distinct states when the model kept the selected field.

## The formula loses the space before calculation

The [grid](../../../apps/dna-grid/src/lib.rs#L1600-L1606) asks for a reference covering the selected cells. For B2 in the same row, [the editor](../../../apps/dna-formula-ui/src/editor.rs#L209-L229) returns `[@Count ]`. [Point mode](../../../apps/dna-formula-ui/src/formula_field.rs#L1490-L1529) inserts that text directly. The [parser](../../../crates/calc-fml/src/reference/structured.rs#L792-L798) trims the text after `@`. It now has the name `Count`, which exists in A. The [stored formula](../../../crates/calc-fml/src/reference/structured.rs#L241-L257) uses that name.

The XLSX still contains both distinct headings. Both C cells and the `Seen` column's `calculatedColumnFormula` contain `Birds[[#This Row],[Count]]`. The nested control stores `Birds[[#This Row],[Count ]]`. In the same file the [whole-column path](../../../apps/dna-formula-ui/src/editor.rs#L239-L245) correctly generates `Birds[[Count ]]`. The same-row path returns before that protection. It could use the heading's own brackets too. There is no need to change the meaning of a formula someone typed.

This differs from [Resize Table](resized-count.md) and [Total Row](total-heading.md), where a later change redirected an existing formula. [Excel sets 34 and 35](../codex-answers.md#copied-tables-filters-headings-and-save-as-answered-on-2-january-2027-sets-34-and-35) cover whole columns. [Set 37](../codex-answers.md#L144) confirms the repair for [pointing within a row](excel-questions/resized-count.md#what-does-pointing-at-the-second-count-insert). The native case passed on `10abf90b0`.

## Checks against the worksheet and the saved file

On isolated [14a46e444](https://github.com/DnaCalc/DnaCalc/commit/14a46e444dfdaa5fbd30361caa8a61d8a09269cc) and [e69fefc87](https://github.com/DnaCalc/DnaCalc/commit/e69fefc87edb27c031d8df55d40c812105ff43ee) I replayed all 768 histories per build. Each used one of 16 starting grids, either column, three entry methods and eight possible edits. I used the editor's table reference generator for pointing, the literal nested form or an address. I checked four calculated values after entry, edit, Undo, Redo and a full calculation after reopening. All 15,360 readings per build matched the model, including its errors.

- In 128 histories the generated reference to B read A. In 96 the rows already differed on entry, including 16 where the totals agreed. In the other 32 only an edit revealed the mistake. Half of those edits were to A.
- The final pair was wrong in 112 files. Independent XML checks found 160 wrong row values, 96 wrong totals and 16 totals that hid wrong rows. The 640 controls kept the selected column.

[Lean](cases/PointColumn.lean) checked what happens if the formula adds one reference to each of several distinct fields, all called `Count` with different amounts of space. If every reference reads the first field, an edit to that field counts once per term and any other edit counts zero times. With three 11s, changing one to 47 should give 69. The prediction is 141 or 33 instead.

On `e69fefc87` I tried 2 through 12 fields, leading and trailing spaces, and changed each position in turn from 11 to 47. The 132 missed changes, 22 multiplied changes and 154 correct nested controls matched that prediction, including after reopening. I checked 2,596 saved terms in 308 files. The proof covers the arithmetic given the reference rule. The worksheet tests establish where that rule applies.

## Run the short case and models

```sh
bash docs/reviews/codex/cases/point-column.sh target/point-column
lean docs/reviews/codex/cases/PointColumn.lean
mkdir -p target/point-model
cp docs/reviews/codex/cases/PointColumn.{tla,cfg} target/point-model/
(cd target/point-model && tlc -workers 1 PointColumn.tla)
```

The [short case](cases/point-column.sh) calls [the arrow handler](../../../apps/dna-formula-ui/src/formula_field.rs#L1323-L1342), checks that it selected B2 and commits the generated draft through Classic. On both builds only the final comparison failed, for the two headings with a space. This was a native Linux test, without a browser, physical keystrokes or live Excel.

TLC stops at `Exact`. To see either of the other traces, leave just `Balanced` or `Independent` on the `INVARIANT` line of the copied configuration. To check the alternative, keep all three and set `Protect = TRUE`.
