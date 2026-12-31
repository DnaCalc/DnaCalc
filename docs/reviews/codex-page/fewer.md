# What-if says that selling one fewer item leaves four fewer in stock

**High · reversed comparison.** In manual calculation mode, What-if combines a previous balance with today's sales in the same column. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh session open [stock.xlsx](cases/stock.xlsx). The initial stock is 8, sold is 2, left is 6. B3 is `=B1-B2`.
2. In Grid choose Formulas → Calculation Options → Manual. Leave Format Stale Values on.
3. Switch to App. Change Sold to 7, press Tab and click **Apply inputs**. Observe [Previous calculation](cases/oldcount.png) under Left.
4. Switch to Grid, select B3 and switch to What-if. Enter 6 for Sold under You try. Read the sentence and the Now column.
5. Without editing any numbers, press F9.

**Observed.** What-if [reports](cases/fewer.png) “With Sold 6, Left goes from 6 to 2.” Now shows Stock 8, Sold 7, Left 6. The status bar says Calculate, but neither the figure nor the advice identifies the old value. [After F9](cases/recount.png) the same comparison goes from 1 to 2.

**Expected.** Selling 7 of 8 leaves 1. Selling 6 leaves 2, an increase of 1. Keeping the last calculated amount on a manual sheet is understandable. A comparison should use the same starting inputs for its arithmetic or warn that it cannot yet determine the change. App and its print summary both marked 6 as a previous calculation.

**Frequency.** 2/2 fresh opens with Manual, both corrected by F9. In a separate fresh open with Automatic the advice went from 1 to 2 immediately.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens. Click Explore after switching to What-if. The advice still went from 6 to 2, then from 1 to 2 after F9.
