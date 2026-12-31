# Down Arrow in the loan Notebook saves 12.25% when the next offer is 15%

**High · wrong saved loan budget.** The borrower steps down a list of increasing rates. The monthly debit falls by 104.18 when it should rise by 87.76. The rate box stays blank, so the borrower sees the more generous surplus without seeing which offer supplied it. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [peak32.xlsx](cases/peak32.xlsx). On Loan select B3. [The 15% offer costs 3,207.07 a month](cases/oldrate32a.png). Switch to Notebook.
2. Open **Borrowing**, below Seats and Classes. Press Home and then Down Arrow once. Check that [13.75% is highlighted between 12.25% and 15%](cases/chooserate32b.png). Press Enter. Wait for [Surplus to read 3074.045651](cases/middlerate32a.png).
3. Leave focus on Borrowing. With the list closed, press Down Arrow once to compare the next offer. Wait for Surplus to change.
4. Switch to Grid → Loan. Check B3 and B8. Choose File → Save As. Open [the download](cases/feesel32b.xlsx) in a fresh session. Check the same cells, Studio B7:B9 and Notebook.

**Observed.** Choosing the middle rate sets 13.75%, but the control loses its selection. After Down Arrow, [Surplus rises to 3178.227491](cases/nextrate32b.png) and Borrowing is still blank. The [reopened loan](cases/newrate32b.png) has 12.25% in B3 and a debit of 3,015.13. [Studio](cases/studiorate32a.png) reports 226,726.17 paid over the term. [Notebook still shows no rate](cases/backrates32a.png).

**Expected.** The selected rate should stay visible. One step down from the middle should select the last offer. With 125,000 borrowed, 48 end-of-month payments, 22,000 still to pay at the end and a monthly fee of 65.50, the debit is `(125000 × (1+r)^48 − 22000) × r / ((1+r)^48 − 1) + 65.50`, where r is the annual rate divided by 12. It rises from 3,119.31 at 13.75% to 3,207.07 at 15%. Using the unrounded debits, the 60,000 deposit and the final payment gives 235,939.22, a difference of **9,213.05**.

**Frequency.** 2/2 fresh starts through saving, reopening and resaving. In the first run Undo in Grid returned the rate to 13.75% and Redo set 12.25% again.

**Control.** In [decimal32.xlsx](cases/decimal32.xlsx) Borrowing still changes Loan!B3. Its choices are `0.1225,0.1375,0.15` in place of `12.25%,13.75%,15%`. The same steps in a fresh session left [0.1375 visible](cases/middlerate32c.png), then [0.15 with a surplus of 2986.289029](cases/nextrate32c.png). The saved copy [reopened with the correct 15% and 3,207.07](cases/newrate32c.png).
