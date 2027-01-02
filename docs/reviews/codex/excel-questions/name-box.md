# Does the Name Box go to Æther when you type Aether?

Record the Excel for Windows build, language and region. Use separate copies for each spelling and command. Record what the Name Box displays, the selected address and any message.

1. Enter 11 and 29 in Sheet1!A1:A2. Create `Æther` with scope Sheet1 and reference `=Sheet1!$A$2`. Do not create a workbook name. Enter `=Aether` in Sheet1!B1 and `=IFERROR(Aether,0)` in Sheet2!A1. Record the stored formulas and values.
2. Select Sheet1!A1. Type `Aether` in the Name Box and press Enter. Does Excel select A2, refuse the jump or create a name? Check both cells, both formulas and every name's scope and reference in Name Manager. If this made an edit, Undo and Redo it. Save, reopen and calculate again.
3. Repeat with `Æther` in the Name Box. Try each spelling with F5 instead. Repeat with the original name scoped to the workbook rather than Sheet1.

The [recorded formula comparisons](../../../../crates/calc-host/tests/names.rs#L573-L596) cover formulas, not these navigation commands. [DNA Calc results and controls](../name-box.md)
