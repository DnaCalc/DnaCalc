# Tabbing toward You try can overwrite a hidden loan offer with a 12% rate

**High · wrong saved scenario.** A borrower trying out a higher interest rate can lose the offer that met the monthly budget. Its payment changes from 4,800 to 4,949.24. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [paid12.xlsx](cases/paid12.xlsx). Choose What-if. In a wide window check the saved cases Renew and Offer. Offer at 11.37704565713% (displayed as 11.38%) gives 4,800 with zero headroom.
2. Narrow the viewport to 410 × 675 CSS pixels and choose **Table**. Leave the comparison scrolled all the way left. In New rate click [the bold 11.50 under Renew](cases/borrow12ain.png). The next visible field to the right is **You try**.
3. Press Tab once. Press Ctrl+A, type `12` and press Tab again. Do not use Keep or Enter in cells. Widen the window and check the two cases and You try.
4. Choose File → Save As. Open [the download](cases/offerchanged12b.xlsx) in a fresh session and inspect What-if in a wide window. Select Offer in the picture, click Enter in cells and check B9, B10 and B12 in Grid. Undo and Redo.

**Observed.** After the first Tab the focus outline disappears. [Even after typing 12](cases/borrow12aedit.png), the visible fields still show 11.50% and 11.38%. Chrome reports focus on “New rate in Offer”, covered by You try. [After the second Tab](cases/borrow12bout.png) You try shows a pale 12.00%. That is its placeholder. The trial is empty.

[On reopening](cases/backrate12b.png), Offer has changed to 12%. Both downloads store 0.12 instead of 0.1137704565713 in Offer’s B9. Renew stays at 11.50% and the worksheet itself is unchanged until Enter in cells. [Applying Offer](cases/ratepaid12b.png) gives 4,949.24 per month on 390,113.58 for 156 months, 149.24 over budget. Undo restores 4,800 on the sheet and Redo brings back 4,949.24.

**Expected.** A saved case that accepts keyboard input needs to be visible with its name and focus mark as the person types. The What-if guide in `docs/user/README.md` distinguishes trying a value from keeping it as a scenario. [Clicking You try directly](cases/ctrlrate12.png) and entering the same 12 left Offer at 4,800 and showed 4,949.24 in the trial.

**Frequency.** 2/2 fresh starts through Save As and inspection of the stored scenarios. Used Chrome viewport emulation at 1.5× in light and 1.25× in dark. Reopened the dark run and checked Enter in cells, Undo and Redo. The earlier [clipped payment](loan-digits.md) affected reading a number. Here the invisible field takes keystrokes and changes the download.
