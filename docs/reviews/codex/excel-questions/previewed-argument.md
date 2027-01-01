# Does Function Arguments quote a valid expression that returns #NAME?

**Waiting for Excel for Windows · 2027-01-01.** [In DNA Calc](../previewed-argument.md) a preview can change the formula even when the error comes from a referenced cell. What does Excel save?

1. In a new workbook type `=MissingBird` in A1. Confirm that the name does not exist and A1 shows `#NAME?`. Enter `=COUNT(0,0)` in B1 and `=COUNT(A1-1,A1-2)` in C1, using the local separator.
2. Select B1 and open Function Arguments. Replace the zeros with `A1-1` and `A1-2`. Wait for each preview, then accept. Record both previews and the formula bar text. Replace A1 with 29. Record B1 and C1, save, reopen and calculate again.
3. Repeat from the starting workbook, accepting immediately, then pausing only after the first box. Note which previews appeared before OK. Repeat with `A1+1` and `A1+2` in both the dialog and C1.
4. Define the workbook name `Birds` as `=Sheet1!$A$1` while A1 shows the error. Repeat with `Birds` and `A1` as the arguments. Record the Excel build, the formulas including any quotation marks, and the counts before and after correcting A1.
