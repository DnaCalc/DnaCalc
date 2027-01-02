# Does changing a workbook name's case remove a sheet from a formula?

Record the Excel for Windows build and region, the formula bar, both names with their scopes and references, and any refusal. Use separate copies for each order. The [recorded lookup examples](../../../architecture/ideas/NAME_FACTS.md#answers) answer which name a formula reads, not what a rename writes.

1. Put 11 and 29 in Sheet1!A1:A2. Define `Robins` for the workbook as `=Sheet1!$A$1`. Enter `=Sheet1!Robins` in Sheet2!B1. Does Excel accept and retain `Sheet1!`? Record the formula and result now and after saving and reopening.
2. In Name Manager change `Robins` to `ROBINS`, then change it back to `Robins`. After each edit record the name and Sheet2!B1. Repeat using `Birds` as the intermediate spelling and with neither rename.
3. Define `Robins` for Sheet2 alone as `=Sheet1!$A$2`. Record B1. Change Sheet1!A2 to 47, save, reopen and calculate again. Repeat with the local name on Sheet1 instead of Sheet2.
4. Try creating the local name before the first rename. Does Excel refuse to rename the workbook name or leave the sheet reference in place?

[DNA Calc results and controls](../name-qualifier.md)
