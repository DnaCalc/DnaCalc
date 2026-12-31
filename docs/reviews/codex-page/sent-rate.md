# Dragging an order to another discount marks it Sent at the old price

**High · saved invoice is 93 too high.** A diagonal Board move changes the status but leaves the discount behind when both rates display as 12%. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh session open [discounts.xlsx](cases/discounts.xlsx). In Grid select C2 and C3 in turn. The formula bar shows 11.56% for Store and 12.49% for Online. Both cells display 12%. Each invoice starts at 10,000 before the discount.
2. Select C2 and open Board. Lanes is Status, Across is Discount and Total is Invoice. [Store is in Draft at the top left, Online in Sent at the bottom right](cases/ratesina.png).
3. Drag Store onto the centre of Online and release. Check the two Sent cards, then return to Grid and select C2.
4. Undo and Redo once each. Save As and open the download in a fresh session. Inspect C2, D2 and the Sent total in Board.
5. For comparison, reopen the original. Select C2:C4 and click Home → Increase Decimal twice. Repeat the same drag.

**Observed.** [Store moves right but stays in the upper band](cases/ratesouta.png). Its status becomes Sent with no warning. Its invoice stays at 8,844. Sent totals 17,595. Undo puts Store back in Draft. Redo repeats the partial move. [The saved book](cases/senta.xlsx) [reopens with Sent and 11.56%](cases/senta.png). D2 still has `=10000*(1-C2)`.

**Expected.** Store should join Online in the lower Sent group. The Board guide in `docs/design/front-end/BOARD.md` says a move enters the destination value. [Showing the decimals](cases/ratesoutc.png) makes the identical drag update both fields together. At 12.49% off, each invoice is 8,751 and the Sent total is 17,502. Changing how many digits are displayed should not change what gets written.

**Frequency.** 2/2 fresh opens through history and reopening, plus the original run from blank. The two-decimal comparison passed once. In a separate table with Discount as the only grouping, both Ctrl+Right and dragging left the order unmoved with whole percentages. Ctrl+Right worked with two decimals.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens through Undo, Redo and Save As. The diagonal move still marked Store as Sent but kept the old 11.56% discount. The invoices totalled 17,595 in Sent.
