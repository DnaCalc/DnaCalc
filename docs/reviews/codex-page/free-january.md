# Moving the calendar gives a new tenant 16 days of free rent

**High · wrong saved bill.** The App collects only a deposit for a new lease and understates the rent roll by 1,600. All earlier bills still look right. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [newyear21.xlsx](cases/newyear21.xlsx). On Units, B9 is 31 January 2027, B13 shows 725.75 due and G7:J7 contain the first day of each billing month.
2. Make room below the lease table. Select G7:J7, press Ctrl+X, select G17 and press Ctrl+V. Select I2. Check that [January now refers to I$17](cases/shift21b.png) and the existing balance is unchanged. Choose File → Save As and continue in the same window.
3. Choose App → Leases. Enter [L05, Active, 1/16/2027, 2/28/2027, 3100 and 1000](cases/sign21b.png) for Lease, Status, Start, End, Rate and Deposit. Click Submit once.
4. Switch to Grid → Units. Select I6. Choose File → Save As and open [the saved bill](cases/more21b.xlsx) in a fresh session. Check I6, K6, N6 and B13, press F9 and check Notebook.

**Observed.** The App [confirms row 5 and shows 1,725.75 due](cases/signed21b.png). On [reopening](cases/rebill21b.png) the January charge and total rent for L05 are both zero. Its balance is just the 1,000 deposit. F9 leaves the figures unchanged. [Notebook](cases/rebnote21a.png) also reports 1,725.75 due. The January formula in I6 reads the empty I$7 while I2:I5 read I$17. In the first download, the Lets table's saved January column formula still refers to row 7 even though all four worksheet formulas have followed the move.

**Expected.** The entry form should calculate the new row using the same calendar as the others. The entry form section of `docs/design/front-end/MINI_APPS.md` says “A column with a formula has no field: the new row calculates it.” January 16 through 31 costs 16 × 3,100 ÷ 31 = 1,600. With the deposit that makes 2,600 for L05 and 3,325.75 due overall. Leaving G7:J7 in place gave [exactly these figures](cases/rebill21c.png) after reopening [the control](cases/more21c.xlsx).

**Frequency.** 2/2 fresh starts through submission, saving, fresh reopening and F9. In the second run Undo of the submission returned the balance to 725.75 and Redo brought it back to 1,725.75 before saving.
