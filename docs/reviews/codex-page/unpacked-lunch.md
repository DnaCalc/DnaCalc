# Board bills a lunch but leaves it off the packing list unless the clerk searches first

**High · invalid order saved.** The kitchen gets two orders to pack instead of three. A 375 charge goes through even though the new order has no status. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [meals23.xlsx](cases/meals23.xlsx). Select B3. Only Special uses a formula for Status, based on its advance. Lunch A and Lunch B have ordinary entries. Status requires Pack or Wait, with Ignore blank off. Each order costs 375.
2. Choose Board. Keep Lanes at Status, Across at None and Total at Price. Leave Find cards empty. Click **+ Card** at the bottom of **Pack**, type [Lunch C](cases/newlunch23x.png), press Enter once and then Escape.
3. Return to Grid and check B5 and F3:F6. Undo once and Redo once. Choose File → Save As.
4. Open [the download](cases/unpacked23.xlsx) in a fresh session. Select F6 and choose Data → Data Validation → Circle Invalid Data.
5. For comparison, repeat from the starting file. This time [type Lunch in Find cards](cases/newlunch23z.png) before adding Lunch C to Pack. This leaves both manually assigned orders visible and hides Special.

**Observed.** With all three orders visible, Board says a formula determines Status. It accepts Lunch C under Pack but [puts it in (Blank)](cases/sentlunch23b.png). Undo removes the order. Redo restores the charge and the blank. [On reopening, Grid circles B5](cases/flagmeal23b.png). The rule extends through B5 but the saved worksheet has no value there. Billed is 1,500, Pack 750 and Wait 375. With the search active, the formula notice disappears and the same action [saves Pack in B5](cases/matched23.xlsx). [The reopened totals reconcile](cases/flagmeal23c.png).

**Expected.** The search should only change which cards are shown. Adding Lunch C to Pack should put 1,125 on the packing list and leave 375 waiting. If Board cannot assign the lane, it should require a valid status before billing the order. The Board guide in `docs/design/front-end/BOARD.md` describes a lane as a column value and a search as a window setting. Here the missing field is the lane itself, unlike [the missing crew on a filtered list](missing-crew.md).

**Frequency.** 2/2 fresh opens without a search saved the invalid order, including one through Undo and Redo. 2/2 fresh opens with the search saved Pack. Both pairs produced identical files within each pair. I reopened both failing downloads and one control. Entering Pack directly in B5 cleared the 375 discrepancy. In another fresh control, I replaced the formula in B3 with the word Pack before opening Board. The displayed statuses and amounts were unchanged. With no search, [Lunch C joined Pack and brought it to 1,125](cases/typedmeal23.png).
