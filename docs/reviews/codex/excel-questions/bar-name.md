# Can Enter change which Robins a formula reads?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** Yes. F2 and Enter changed 11 to 29 without changing the displayed text. DNA Calc deliberately shows `=[0]!Robins` for the workbook reference in this case. It keeps 11 on Enter. FORMULATEXT gives Excel's text.

Use Excel for Windows in Automatic. Record the build, region, displayed formulas, both counts and any refusal. [Set 32](../../codex-answers.md#names-that-differ-in-case-only-answered-on-2-january-2027-set-32) covered the workbook reference without a tab named after the file.

1. Save a workbook as `Birds.xlsx`. Put 11 and 29 in Sheet1!A1:A2. Give a second tab the name `Birds.xlsx`. Define workbook `Robins` as `=Sheet1!$A$1` and `Robins` on the second tab alone as `=Sheet1!$A$2`.
2. Enter `=Sheet1!Robins` in both B1 and C1 on Sheet1. Record what Excel displays for each. Click in B1's Formula Bar and press Enter without typing. Leave C1 alone. Do the counts or the displayed formulas change?
3. Change A2 to 47, save and reopen. What do B1 and C1 give now? In a copy of the XLSX compare the two saved formulas. Does Excel distinguish the tab from the file?
4. Repeat in fresh copies appending `+0` before Enter and keeping the second tab named `Sheet2` instead. Also try entering a reference to the second tab's own `Robins` in a new cell. How does Excel show it?

[DNA Calc results and TLA+ counterexample](../bar-name.md)
