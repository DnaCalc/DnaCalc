# What does FORMULATEXT return for a workbook name?

Use Excel for Windows in Automatic. Record the build, region and exact spelling, including quotation marks. The [recording of the name](../../codex-answers.md#L127-L133) distinguishes the Formula Bar from the saved formula. It does not give the result of FORMULATEXT.

1. Save a workbook as `Birds.xlsx` with one sheet. Enter 11 in Sheet1!A1. Define workbook `Robins` as `=Sheet1!$A$1`. Enter `=Robins` in B1 and `=Sheet1!Robins` in B2.
2. Enter `=FORMULATEXT(B1)` in C1 and `=FORMULATEXT(B2)` in C2. Compare both strings with the Formula Bar for B1 and B2. In D2 enter `=IF(EXACT(C2,"=Birds.xlsx!Robins"),B2,0)`, using the exact displayed text between the double quotes if it differs.
3. Change A1 to 47, save and reopen. Do the strings still agree? Does D2 give 47? Repeat in a workbook named `Birds 1.xlsx`.

[DNA Calc case and controls](../formula-bar-text.md)
