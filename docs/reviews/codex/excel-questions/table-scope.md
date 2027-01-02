# Does renaming the table alone change the sum?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** The rename keeps the table reference, as in the repaired DNA Calc. Entering the displayed formula again is a different operation.

Use Excel for Windows in Automatic. Record the build, region, any refusal and each cell's result and Formula Bar text. Do not re-enter a formula after the rename. The [earlier recording](../../../../crates/calc-host/tests/fixtures/engine/tableparam-enter/scenario.json#L32-L71) tested re-entry.

1. Enter `Count`, `7` and `22` in C1:C3. Create a table with headers called `Birds`.
2. Enter these formulas separately. Save a copy before the rename.

   | Cell | Formula |
   |---|---|
   | E1 | `=LET(Finch,11,Birds,SUM(Birds),Birds+Finch)` |
   | E2 | `=LET(Finch,11,Birds,SUM(Birds[]),Birds+Finch)` |
   | E3 | `=LET(Finch,11,Birds,SUM(Birds[Count]),Birds+Finch)` |
   | E4 | `=LET(Finch,11,SUM(Birds)+Finch)+LET(Birds,0,Birds)` |
   | E5 | `=LAMBDA(Finch,SUM(Birds)+Finch)(11)+LAMBDA(Birds,Birds)(0)` |

3. On Table Design change the table name to `Finch`. What do E1:E5 give now? Undo and redo the rename. Save another copy.
4. Change C2 to 15. Calculate in full, save and reopen. Rename the table back to `Birds`. Which sums still follow C2?
5. In the worksheet XML of the two copies, what appears inside each SUM? In particular, does the first file distinguish `Birds` from `Birds[]` and does the second use `_xlpm.Finch` anywhere inside SUM?

Separately, start with a new workbook and only E1:E3 from step 2, using `Birds3` in place of `Finch`. Copy the sheet within that workbook. What name does Excel give the copied table? Do all three totals on the copy follow a change to its C2? If the generated name differs, repeat in a fresh workbook using that name in place of `Birds3`.

[DNA Calc results and counterexample](../table-scope.md)
