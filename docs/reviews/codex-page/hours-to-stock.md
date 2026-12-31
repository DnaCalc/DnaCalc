# A What-if trial of 41 hours replaces the stock formula in a different workbook

**High · formula lost and wrong stock saved.** Testing wages in one book, then changing sales in a second, leaves the second book with stock of 41 instead of 80. Revenue still looks right. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start in a fresh browser session. Paste this at A1 in a blank workbook.

   ```tsv
   Hours	10
   Rate	25
   Wages	=B1*B2
   ```
2. Select B3, switch to What-if and enter `41` under You try for Hours. Press Enter. Check [wages of 1025](cases/hours.png). Leave the trial open without pressing Keep or Enter in cells.
3. Click **File → New**. In the new book paste this at A1. Select B1 and check [the stock formula](cases/stockstart.png).

   ```tsv
   Stock	=30+50
   Price	25
   Sold	4
   Revenue	=B2*B3
   ```
4. Select B4, switch to What-if and check You try before typing. Enter just `5` for Sold and press Enter. Click **Enter in cells**.
5. Return to Grid and inspect B1. Undo once and Redo once. Save As and open the download in a fresh session.

**Observed.** What-if announces two inputs, Sold and Price, but [also shows B1 with 41 already filled in](cases/carrytrial.png). The [preview of the sale](cases/tryfive.png) lists B1 without saying where 41 came from or that it will replace a formula. Grid gets Sold 5 and Revenue 125, and Stock becomes the constant 41. Undo restores `=30+50` and Sold 4. Redo loses the formula again. [The reopened copy](cases/stockend.png) and [saved workbook](cases/stock41.xlsx) both have 41 in B1.

**Expected.** Only Sold should change. Revenue is 25 × 5 = 125 and Stock should still be 30 + 50 = 80. The What-if guide (`docs/design/front-end/WHAT_IF.md`, introduction and §4) describes exploring one workbook, with trial values kept in the window. Reusing the window should never turn hours tried in one workbook into a proposed change to inventory in another.

**Frequency.** 2/2 fresh starts through reopening. Also reproduced once through File → Open with [this existing sales file](cases/start80.xlsx) in step 3. In a [control starting directly with the sales book](cases/cleantrial.png), the identical sale preserved the formula. No saved scenarios or extra sheets were involved.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh starts. At step 2 click Explore on the results and inputs page before entering 41. The stock workbook opens What-if with the earlier trial. [Trying Sold 5](cases/soldprice11a.png) and entering the result still replaces B1 with 41. Saved both, then [reopened the second](cases/stockend11.png) with Stock 41 and Revenue 125.
