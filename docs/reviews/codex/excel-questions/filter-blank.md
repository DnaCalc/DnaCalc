# Does Reapply follow site 2 when a list gets shorter?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** Yes. Reapply shows row 2 and hides the blank row 3. The list offers 2 checked and blanks unchecked.

Use Excel for Windows in Automatic. Record the build, region, filter choices, hidden rows and E1:G1 at each step.

1. Enter `Site` and `Birds` in A1:B1, 11 and 29 in B2:B3 and 2 in D1. In A2 enter `=SEQUENCE(D1,1,3-D1)`. In E1:G1 enter `=SUBTOTAL(109,B2:B3)`, `=COUNTBLANK(A2:A3)` and `=SUMIF(A2:A3,2,B2:B3)`.
2. Turn on Filter over A1:B3 and select only 2 under Site. Save as XLSX and reopen. Change D1 to 1. Let calculation finish.
3. Open the Site filter and cancel without changing the selection. Does it offer 2 and blanks? Choose **Data > Reapply**. Does the visible row change from 3 to 2? Save, reopen and record the results before and after a further Reapply.
4. Repeat without closing the original workbook, then in another copy reopening both before and after the edit. Does the order change the result?

[DNA Calc case and controls](../filter-blank.md)
