# What-if accepts a deposit that leaves the cash reserve 3,000 short

**High · invalid loan budget saved.** Enter in cells allows a business to commit more cash than its deposit rule permits. It also blocks a viable loan. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [offers35.xlsx](cases/offers35.xlsx). On Press, Cash is 86,000 and Reserve is 21,000. Deposit in B4 has a custom Stop rule `=AND(B4>=0,B4<=B2-B3)`. B6 allows 36, 48, 60 or 72 months.
2. Switch to What-if. Under **You try**, enter `83000` for Cash, `60` for Months and `65000` for Deposit. Press Enter after each. Leave Fee alone. [Left shows 18,000](cases/trycash35x.png).
3. Click **Enter in cells** once. Return to Grid and check B2:B6 and B11:B15. Choose File → Save As.
4. Open [the download](cases/commitcash35y.xlsx) in a fresh session. Select B4, press F9 and use Data → Data Validation → Circle Invalid Data.

**Observed.** The three values [go into the worksheet together](cases/applycash35x.png) without warning. The monthly debit of 4,987.33 fits the 5,200 budget. The workbook's own Decision formula says Reject. [On reopening, Grid circles the 65,000 deposit](cases/checkcash35y.png).

**Expected.** Refuse this combination and leave the worksheet as it was. With 83,000 available, the deposit may be at most 83,000 − 21,000 = 62,000. The 65,000 would fit only with the old 86,000 or more. In a fresh control, entering 83,000 in Grid B2 first and then trying 60 months and 65,000 in What-if produced [a validation refusal](cases/warncash35c.png). B4 and B6 stayed at 60,000 and 48. The What-if guide in `docs/design/front-end/WHAT_IF.md`, section 3, describes Enter in cells as one undoable change.

**Frequency.** 2/2 fresh opens through saving, fresh reopening and checking invalid data. In the first run Undo restored all three original figures and Redo committed the shortfall again.

**Reverse check.** With [90,000 cash, 60 months and a 69,000 deposit](cases/trycash35d.png), exactly 21,000 remains. Enter in cells [refused the valid offer](cases/warncash35d.png) twice, once while making the example and once after a fresh open. Entering 90,000 in Grid first made [the same offer work](cases/applycash35e.png), with 302.66 spare each month and Decision set to Accept. This happens in What-if without any App in the book. [Apply inputs in App](stock-limit.md) has a similar problem with a stock limit.
