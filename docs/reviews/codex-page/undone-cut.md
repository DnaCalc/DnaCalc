# Editing Shipping after an undone cut changes the rental balance from 1,900 to −310

**High · lost formula and wrong saved balance.** Two Notebooks silently share one editable deposit. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [rents12.xlsx](cases/rents12.xlsx). Choose Notebook and select Rentals from the name menu at top left. Deposit is `=7*350`, Rent is 550 and Balance is `=Deposit-Rent`, giving 1,900.
2. Click the Deposit entry once, outside its name. In command mode press **X** to cut it, then click **Undo** in the title bar. Check that [Deposit is back in Rentals](cases/returned12a.png).
3. From the Notebook name menu choose Shipping. Click the Freight entry and press **V**. [Deposit appears below Freight](cases/pasted12a.png).
4. With the pasted entry selected, press Enter, Ctrl+A, type `=12*20` and press Ctrl+Enter. Check [Shipping now shows 240](cases/cost12a.png). Switch back to Rentals.
5. Click Undo, then Redo. Choose File → Save As. Open [the download](cases/rentend12a.xlsx) in a fresh session and inspect both Notebooks.

**Observed.** Rentals has lost `=7*350`. It now uses the shipping calculation, leaving 240 − 550 = −310. Undo restores 1,900 and Redo returns to −310. [The loss survives reopening](cases/rentopen12a.png). In the download, both Deposit entries point to B2 on the same worksheet. The only deposit formula there is `12*20`.

**Expected.** Undo put the cut entry back. Pasting elsewhere should either be refused or create a separate copy. There was no request to link the two budgets. The user guide in `docs/user/README.md`, “Several of one kind”, says each Notebook keeps its formulas on its own worksheet. In a control with **C** instead of **X** and no Undo, Shipping kept 240 and [Rentals kept 1,900](cases/rentopenc.png) after reopening. The file contained both formulas on separate worksheets.

**Frequency.** 2/2 fresh opens through Undo, Redo and reopening. In a separate trial, pasting back into the original Notebook after undoing the cut was refused with “The cut cell is already in the Notebook.” No worksheet or Notebook was deleted in this test.
