# Renaming Price to Each drops the price from a sale and records four loaves for zero

**High · lost entry and wrong saved takings.** Changing one table heading while a sale is pending leaves the item and quantity in the form but clears its price without warning. A clerk who submits the sale is 80 short. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [receipts12.xlsx](cases/receipts12.xlsx). Switch to App → Page 1. Enter Item `Bread`, Units `4` and Price `20`. Press Tab and leave [the sale](cases/prior16a.png) unsubmitted.
2. Switch to Grid. Replace the heading in C1 with `Each` and press Enter. Select D5 and return to App. Look at [the draft](cases/after16a.png). Click Submit once.
3. Return to Grid. Select D6 and check C6, F2 and F3. Use Save As and open [the download](cases/price16b.xlsx) in a fresh session. Check Grid and App.

**Observed.** The Each field appears in the same place, empty. The App confirms a fifth row, [Bread × 4 at zero](cases/back16b.png). On reopening, [C6 is blank and D6 still contains the correct multiplication](cases/opened16a.png). Sales stay at 222.25 and net sales after refunds at 182.25.

**Expected.** The heading changed on the same column. Its existing prices are intact and the formula still uses C6. Keep the pending 20 too, or ask the clerk to review it before recording the sale. In a fresh control, making the same trip to D5 without editing C1 [kept 20, charged 80 and gave 302.25 gross and 262.25 net](cases/get16c.png).

**Frequency.** 2/2 fresh opens through submission, save and fresh reopen. In the second run Undo removed the new row and Redo restored it with a zero amount. Unlike [the lost shift payment](shift-pay.md), the price field remains editable throughout. No sort, formula in Price or change to the table size is needed to lose the draft value.

**A change of case is enough.** Repeat step 2 with `price` in lowercase. Before Submit, click Undo in the App and then Redo. Undo restores Price and 20. Redo [clears the price again](cases/lower16.png). Submit saves a zero sale as above, confirmed after reopening in 2/2 further fresh sessions.

**Recovery before submitting.** In two more fresh sessions I [entered 22 under Each](cases/correct16d.png) after step 2, tabbed out, then clicked Undo instead of Submit. The heading returned to Price and [the original 20 came back](cases/unname16e.png). Submitting then charged 80. Check the figure after Undo before recording the sale.
