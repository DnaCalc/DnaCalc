# What does FORMULATEXT return for a workbook name?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** FORMULATEXT gives the file name, also when a tab with that name defines its own `Robins`. DNA Calc gives the same result. The [Save As question](#which-file-name-does-save-as-leave-in-the-saved-results) remains open.

Use Excel for Windows in Automatic. Record the build, region and exact spelling, including quotation marks. The [earlier recording](../../codex-answers.md#names-that-differ-in-case-only-answered-on-2-january-2027-set-32) distinguishes the Formula Bar from the saved formula.

1. Save a workbook as `Birds.xlsx` with one sheet. Enter 11 in Sheet1!A1. Define workbook `Robins` as `=Sheet1!$A$1`. Enter `=Robins` in B1 and `=Sheet1!Robins` in B2.
2. Enter `=FORMULATEXT(B1)` in C1 and `=FORMULATEXT(B2)` in C2. Compare both strings with the Formula Bar for B1 and B2. In D2 enter `=IF(EXACT(C2,"=Birds.xlsx!Robins"),B2,0)`, using the exact displayed text between the double quotes if it differs.
3. Change A1 to 47, save and reopen. Do the strings still agree? Does D2 give 47? Repeat in a workbook named `Birds 1.xlsx`.

[DNA Calc case and controls](../formula-bar-text.md)

## Which file name does Save As leave in the saved results?

1. In a fresh `Birds.xlsx` with Automatic calculation, put 11 in Sheet1!A1 and define workbook `Robins` as `=Sheet1!$A$1`. Enter `=Sheet1!Robins` in B1, `=FORMULATEXT(B1)` in C1 and `=IF(EXACT(C1,"=Wren.xlsx!Robins"),B1,0)` in D1. Wait for calculation to finish and save.
2. Save As `Wren.xlsx`. Before saving again, preserve a copy of the file in a separate folder under the **same name**. Record the Formula Bar for B1, C1's text, D1's value and whether the workbook shows unsaved changes. Save again without editing.
3. In the two XLSX packages compare the worksheet formulas, their `ca` flags and the saved `v` values for B1:D1. Also record the workbook's calculation settings. Open each copy separately in a fresh Excel session. What do C1 and D1 show before and after full calculation? Distinguish the values in the packages from anything calculated on opening.

[DNA Calc Save As case](../saved-file-name.md)
