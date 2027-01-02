# Does Excel keep the space before the closing bracket?

Use Excel for Windows in Automatic. Record the build, region, any refusal, the actual headings including spaces, formula text and results. Use a new workbook for each order.

1. Put `Count` in A1, `Other` in B1, 11 in A2 and 29 in B2. Make A1:A2 a table with headers called `Birds`. Leave B outside it.
2. Type `=IFERROR(SUM(Birds[Count ]),0)` in F1, including one ordinary space before `]`. Put `=SUM(Birds[Count])` in F2. Does Excel accept F1? If so, does the Formula Bar keep the extra space? Save a copy and check the stored formula too.
3. Change B1 to `Count` followed by one space. Resize the table to A1:B2. In a second workbook resize first, then change B1. Does Excel preserve both distinct headings? Which column does F1 read in each order?
4. Resize back to A1:A2. Undo and redo. Change A2 to 47, calculate in full, save and reopen. What formulas and results remain in F1:F2?

Separately, start with headings `Count`, `Double` and `Count` followed by a space in A1:C1. Put 11 in A2 and 29 in C2. Make only A1:B2 a table called `Birds`. In B2 enter `=IFERROR(Birds[[#This Row],[Count ]]*2,0)`. If accepted, resize to A1:C2 and back. Save and reopen, then enter 47 in A3. What does Excel put in B2 and B3, and what `calculatedColumnFormula` does it save?

If Excel refuses the extra space, record the refusal before trying the exact heading as a control. [DNA Calc results](../resized-count.md)

## Does a visible total follow the same heading as a hidden one?

Start a separate workbook. Put `Count` followed by one ordinary space in A1, `Robin` in B1, 11 in A2 and 29 in B2. Make A1:B2 a table called `Birds`. Turn on Total Row. In both A3 and F1 enter `=SUBTOTAL(109,Birds[Robin])`.

Change B1 to `Count` without a space. Record the actual headings including spaces and any numbering. Type `Robin` back in B1, change B2 to 47, calculate in full, save and reopen. Repeat with Total Row off just for the first change to B1. Turn it back on before typing `Robin` again.

What do A3, B3 and F1 show after each step? Does A's saved `tableColumn` have `totalsRowFunction="custom"` and a formula, or a built-in function? Record any normalization or refusal before trying `+0` after the SUBTOTAL in A3. [DNA Calc results](../total-heading.md)

## What does pointing at the second Count insert?

[Sets 34 and 35](../../codex-answers.md#copied-tables-filters-headings-and-save-as-answered-on-2-january-2027-sets-34-and-35) cover the whole column. This question concerns a single cell in the same table row. Use Excel for Windows with automatic calculation and table names in formulas enabled. Record the build, region, actual heading text and any automatic changes.

1. Make A1:C3 a table named `Birds` with headings `Count`, `Count ` (one trailing space) and `Seen`. Put 11 and 29 down A, 29 and 11 down B. Leave C2:C3 empty.
2. In C2 type `=`, press Left once and accept. Which reference appears before and after Enter? Does C3 fill? Record C2:C3 individually as well as their sum. In a separate copy point with the mouse.
3. Change A2 to 29. Undo and redo. Change B2 to 47. Record C2:C3 at each step. Save and reopen. Which heading appears in each saved formula and in the table's `calculatedColumnFormula`?
4. Repeat with a leading space instead of a trailing space. In fresh copies compare pointing with typing `=[@Count ]`, `=[@[Count ]]` and `=B2` for the trailing-space heading. Record any refusal separately.

[DNA Calc results](../point-column.md)
