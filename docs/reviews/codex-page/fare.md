# Deleting a heading turns a trial fare into the entire ticket bill

**High · lost formula and wrong amount saved.** What-if changes a school trip budget from 1,750 due to a surplus of 450. This happens within a single sheet of one workbook. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start with a fresh blank workbook. Paste these six rows at A1.

   ```tsv
   Draft	December
   Pupils	45
   Fare	49
   Tickets	=B2*B3
   Grant	500
   Due	=B4-B5
   ```
2. Select B6 and open What-if. Under You try, set Fare to `50` and press Enter. Check [the proposed 1,750 due](cases/cuttrya.png). Leave the trial open.
3. Switch to Grid. Right-click row number 1 and choose Delete. Select B3. [Tickets is now B3](cases/cutga.png), with formula `=B1*B2` and value 2,205.
4. Select B5 and return to What-if. Without editing anything, read You try and click **Enter in cells**. Inspect B3 in Grid.
5. Undo once, then Redo once. Save As, open the download in a fresh session and select B3.

**Observed.** What-if still counts three inputs, but [a fourth row called B3 now holds the trial 50](cases/cutwia.png). The preview changes to −450. There is no warning about losing a formula. Applying the trial leaves Fare at 49 and replaces the entire ticket calculation with the constant 50. Undo restores the formula, Redo removes it, and [the saved copy](cases/cutb.xlsx) [reopens at −450](cases/cutendb.png).

**Expected.** The trial should follow Fare to B2 or clear when the layout changes. The What-if guide in `docs/design/front-end/WHAT_IF.md` §1 distinguishes inputs from the formulas that relate them. Deleting an unrelated heading should never turn the chosen input into a calculated bill. At 50 each, 45 tickets cost 2,250 and the grant leaves 1,750 due.

**Frequency.** 2/2 fresh books through history and reopening. In a third fresh book, pressing Escape before leaving What-if, then trying Fare 50 again after deleting the row, [kept the formula and gave 1,750](cases/cutok.png). No scenario was saved. The [other trial loss](hours-to-stock.md) requires switching workbooks. Here a row deletion alone redirects a trial within the same budget.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** Still present in 2/2 fresh starts through saving. At step 2 click Explore before entering Fare. After the row deletion both runs proposed B3 = 50. The second download reopened with Tickets 50, Fare 49 and Due −450.
