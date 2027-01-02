# Which definition survives Copy Sheet?

In Excel for Windows, start a blank workbook. Record the build and any spelling Excel changes in the names or formulas. If it refuses a definition or asks how to handle a conflict, record the message and choices.

1. Set `Sheet1!A1` to 11. Define `Aether` for the workbook as `=Sheet1!$A$1`. Define `Æther` (U+00C6 followed by `ther`) for Sheet1 as `=29`.
2. Enter `=Æther` in B1 and `=Aether` in C1. Record both formulas and results.
3. Copy Sheet1 to the end of this workbook. In Name Manager record each name, scope and **Refers to**. Record the two formulas and results on both sheets.
4. Change only the copy's A1 to 47. Save as XLSX, reopen and calculate again. Which cells, if any, changed to 47? Does the copy still have a local name referring to `=29`?

Repeat with `Æther` in both scopes. [DNA Calc keeps the constant only with the same spelling in these two trials](../copied-local-name.md).
