# What-if shows a January booking at December’s lower rate

**High · misleading quote.** A rejected date stays in You try even after the warning disappears. The same visible date and number of nights yield quotes of 700 and 1,050. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. From blank, paste the following into A1. Select B3 and switch to What-if. Check Start under Now is 12/30/2026 and Charge is 400.

   ```
   Start	2026-12-30
   Nights	4
   Charge	=B2*IF(B1>=DATE(2027,1,1),150,100)
   ```

2. Under You try, enter `1/1/2027` for Start, press Enter, then enter `6` for Nights and press Enter. Note the [status message](cases/staystatus.png). Click Enter in cells.
3. Change just Nights under You try to `7` and press Enter. Read the [trial quote](cases/sevena.png) and [status bar](cases/nostatusa.png).
4. In that same Start field replace the date with its serial number `46388` and press Enter. Compare the [revised quote](cases/jana.png).
5. Enter in cells, go to Grid and Undo. Select B1 to see the date in the formula bar. Save As and reopen in a fresh session.

**Observed.** Step 2 rejects the date as “not a number” in the status bar but leaves it in the trial field. Only the six nights are committed. At step 3 the warning is gone. Under You try, Start is 1/1/2027, Nights is 7 and Charge is 700. Only Nights is bold. At step 4 the fields still read 1/1/2027 and 7, now both bold, and Charge is 1,050. Undo of the second entry and [reopening](cases/decopen.png) confirm [the first booking](cases/december.xlsx) actually started in December at 600 for six nights.

**Expected.** A date entered in the format shown in Start should work like the corresponding serial. Seven nights beginning on January 1 cost 7 × 150 = 1,050. If the field cannot accept that spelling, it should show which date is actually being priced or flag the rejected field while it is visible. As a control, an [App using the same worksheet](cases/janapp.png) accepted 1/1/2027 and seven nights together and charged 1,050.

**Frequency.** 2/2 fresh workbooks through both quotes and Undo. Checked Redo once and saved and reopened the December state once.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh books through the two seven-night quotes. Click Explore on opening What-if. Both showed 1/1/2027 and 700, then 1/1/2027 and 1,050 after entering the serial.
