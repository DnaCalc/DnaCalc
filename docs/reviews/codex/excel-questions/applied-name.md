# Which references does Apply Names leave alone?

In Excel for Windows record the build, any messages, the checked names and the state of **Ignore Relative/Absolute**. Use the defaults. Record formula text as well as values immediately before and after the command and after the edit and reopening.

## The same word in a formula

1. In a blank workbook put 11 in Sheet1!A1. Define `Birds` for the workbook as `=Sheet1!$A$1`.
2. In B1:E1 enter `=A1`, `=LET(Birds,29,A1+Birds)`, `=LAMBDA(Birds,A1+Birds)(29)` and `=LET(Nests,29,A1+Nests)`.
3. Select B1 alone. Use **Formulas > Define Name > Apply Names**. Which references change? Repeat in a fresh copy with B1:E1 selected explicitly if only B1 changes.
4. Change A1 to 47. Save as XLSX, reopen and calculate again. Do the three sums still agree?

## A name on the sheet

In a new workbook put 11 in Sheet1!A1 and 7 in A2. Define `Aether` for the workbook as `=Sheet1!$A$1`, `Æther` (U+00C6 followed by `ther`) for Sheet1 as `=29` and `Nests` for the workbook as `=Sheet1!$A$2`. Record any refusal or spelling change. In B1:E1 enter `=A1`, `=A2`, `=A1+A2` and `=Æther`. Repeat steps 3 and 4. Does B1 follow A1 to 47? Repeat with `Æther` in both scopes.

[DNA Calc results and controls](../applied-name.md)
