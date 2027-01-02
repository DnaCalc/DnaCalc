# How does Excel write GRÖSSE inside LET after a name change?

**[Excel for Windows, set 33](../../codex-answers.md#names-copied-tables-and-saving-answered-on-2-january-2027-set-33):** Excel agrees with the repaired DNA Calc. `GRÖSSE` still reads the workbook name beside a local `Größe`.

[Excel 16.0 build 20326](../../../../crates/calc-value/src/name_case.rs#L14-L40) gave 198 for `=LET(Größe,21,GRÖSSE*2)` when the workbook name `Größe` held 99. That answers the direct calculation. What do the commands below write when the name refers to a cell?

Use separate workbooks in Excel for Windows. Record the build, region, stored name, formulas, values and any refusal. Distinguish `ß` (U+00DF), `ẞ` (U+1E9E) and two letters `SS`.

1. Put 99 in Sheet1!A1. Define `GRÖSSE` for the workbook as `=Sheet1!$A$1`. In B1:D1 enter `=LET(Größe,21,A1*2)`, `=IFERROR(LET(Größe,2,A1*Größe),0)` and `=LAMBDA(Größe,A1*Größe)(2)`. Select B1:D1 and apply `GRÖSSE` with **Ignore Relative/Absolute** selected. Which references change?
2. In a fresh copy start with the workbook name `Seen` for the same cell. Use `Seen` instead of `A1` in the three formulas. Rename `Seen` to `GRÖSSE` in Name Manager. Which formulas change?
3. In each copy compare the results with `=GRÖSSE*2`. Save as XLSX, reopen and recalculate. Change A1 to 47 and repeat. In the worksheet XML, does `GRÖSSE` carry `_xlpm.`? Does FORMULATEXT give the same spelling as the Formula Bar? What happens if you enter that text again?
4. Repeat with `Gröẞe` as the local name, leaving `GRÖSSE` unchanged. Does either command behave differently?

[DNA Calc results and controls](../let-workbook-name.md)
