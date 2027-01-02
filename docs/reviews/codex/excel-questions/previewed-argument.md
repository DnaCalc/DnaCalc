# Does Function Arguments quote a valid expression that returns #NAME?

**[Excel for Windows 16.0.20729, January 2](../../codex-answers.md#L120-L125):** COUNT left the entries unquoted. UPPER and the second box of IF quoted even cell references and known names when the answer was `#NAME?`. DNA Calc deliberately keeps those as references in every function. [Set 32](../../codex-answers.md#L127-L133) confirmed that Excel recognizes `STRASSE` as `Straße` in the dialog too.

Original questions about preview timing:

1. In a new workbook type `=MissingBird` in A1. Confirm that the name does not exist and A1 shows `#NAME?`. Enter `=COUNT(0,0)` in B1 and `=COUNT(A1-1,A1-2)` in C1, using the local separator.
2. Select B1 and open Function Arguments. Replace the zeros with `A1-1` and `A1-2`. Wait for each preview, then accept. Record both previews and the formula bar text. Replace A1 with 29. Record B1 and C1, save, reopen and calculate again.
3. Repeat from the starting workbook, accepting immediately, then pausing only after the first box. Note which previews appeared before OK. Repeat with `A1+1` and `A1+2` in both the dialog and C1.
4. Define the workbook name `Birds` as `=Sheet1!$A$1` while A1 shows the error. Repeat with `Birds` and `A1` as the arguments. Record the Excel build, the formulas including any quotation marks, and the counts before and after correcting A1.

## Does the dialog recognize STRASSE as Straße?

With the error in A1, define `Straße` as `=Sheet1!$A$1`. Replace the zero in `=COUNT(0)` through Function Arguments with `STRASSE`. Record the preview and the spelling and quotes in the resulting formula. Correct A1 to 29 and compare with directly entering `=COUNT(STRASSE)`. Repeat using `Straße` in the dialog. [DNA Calc's preview](../previewed-argument.md#the-dialog-quotes-strasse) changes the count only for the alternate spelling.
