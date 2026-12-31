# Clearing a Notebook spill error leaves 675 out of the payment total

**High · wrong saved payment amount.** Notebook offers to move a blocked list. After the move, both bills appear and the error disappears, but the transfer covers just the first bill. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [ow20if.xlsx](cases/ow20if.xlsx). All three expenses are Paid. In Notebook, Owed returns zero until bills come due. Transfer is `=SUM(Owed)`. Outstanding independently reads the total in Sheet1 F1.
2. In Grid select B3 and paste two lines, each containing `Due`. Check that [Bus and Food are Due and F1 is 2,075](cases/tripdue20a.png).
3. Switch to Notebook. Owed now needs two rows and Transfer blocks the second one. Under [the spill error](cases/warn20b.png) choose **Review lane move to Notebook!A10**, then **Apply** at the top.
4. Compare Owed, Transfer and Outstanding. Choose File → Save As. Open [the saved copy](cases/payable20b.xlsx) in a fresh session and return to Notebook.

**Observed.** [Owed lists 1,400 and 675](cases/reopened20b.png). Transfer says 1,400 and Outstanding says 2,075. F9 leaves the discrepancy. In the saved file the name Owed refers to `Notebook!$A$10`, the first value alone.

**Expected.** The list named Owed should still supply the entire result to Transfer, so 1,400 + 675 = 2,075. Section 6.2.2 of `docs/design/front-end/book/06-notebook.md` describes a moved formula keeping its name and shows the name for an array referring to its whole spill, such as `Notebook!$A$10#`.

**Frequency.** 2/2 fresh opens through save and fresh reopen, also seen when building the example. In the first run Undo brought back the spill error. Redo cleared it and returned the short total.

**Control.** In a fresh run at step 3, double-click the formula beside Owed, select all and re-enter the same formula with Ctrl+Enter.

```
=IF(Sheet1!F1>0,FILTER(Table1[Cost],Table1[Status]="Due"),0)
```

[Both totals are 2,075 after reopening](cases/reopened20c.png). In [this copy](cases/payable20c.xlsx), Owed refers to the whole spill at A10. The two books have the same expenses and the same Transfer formula.

**Adding another bill makes the transfer smaller.** Open the step 4 download, select B2 in Grid, switch to Board, click Venue and press Ctrl+Right to move it from Paid to Due. In 2/2 fresh opens of the affected downloads, [Transfer fell from 1,400 to 850](cases/alldebts20b.png) while Outstanding rose to 2,925. The same action on the control [raised both totals to 2,925](cases/alldebts20c.png).

## With the transfer in Grid there is no warning at all

1. Open [silent20.xlsx](cases/silent20.xlsx) afresh on the same build. Notebook contains only Owed with the same IF and FILTER formula. Sheet1 F2 now contains `=SUM(Owed)`.
2. Paste the two Due entries at B3 as above. Check F1 and F2, then switch to Notebook.
3. Save As and open [the result](cases/quiet20v.xlsx) in a fresh session.

[Notebook shows both expenses](cases/quietback20v.png) without a spill error or a move. [Grid pays just 1,400 against 2,075](cases/silentback20v.png). Owed still names only B2 on the Notebook sheet. Seen in 2/2 fresh opens through saving, with one download also reopened and resaved. This narrows the problem to the result growing from a single zero to a list. The suggested move leaves the same short total.
