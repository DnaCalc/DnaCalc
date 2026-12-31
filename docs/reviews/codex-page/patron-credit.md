# After a price sort, Reset on Student price gives a patron a 730 credit

**High · wrong saved bill.** A ticket clerk can turn a settled 750 sale into a 20 sale with a 730 refund apparently due. The eight bookings and the cash received stay the same. Nobody has to enter a price. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [student31.xlsx](cases/student31.xlsx) in a fresh session. On Gate select K3. The small table at J1:K5 has Student at 45 and Patron at 775. Choose App → Prices. Check [Student price 45, Total bills 2,560.75 and Credit 0](cases/startfee31x.png). Leave everything alone.
2. Return to Grid. In **J1**, open the Pass heading arrow and choose **Sort A to Z**. Select K3. [Patron now occupies row 3 and Student row 5](cases/alphafees31y.png). Bills and credit are unchanged.
3. Choose App → Prices again. [Student price now reads 775](cases/sortapp31x.png). Click **Reset** once. Check Total bills and Credit.
4. Switch to Grid. Inspect K3, K5 and ticket 502 in row 3. Use File → Save As and open [the download](cases/pricesend31y.xlsx) in a fresh session. Select G3 and check App → Totals.

**Observed.** [Reset puts 45 in the field and creates a 730 credit](cases/priceend31x.png). [On reopening](cases/backcredit31y.png), Patron and Student both cost 45. G3 still looks up the correct pass. It charges 45 less the 25 discount, leaving a balance of 20 − 750 = −730. [Totals shows −76.25 outstanding](cases/bankcredit31y.png) instead of 653.75. Bills have dropped to 1,830.75.

**Expected.** Sorting changed no price, so resetting Student price should leave Student at 45 and Patron at 775. Ticket 502 should still cost 775 − 25 = 750, paid in full. The section “When the worksheet changes” in `docs/design/front-end/MINI_APPS.md` says a field stays with its cells when they move. It does not mention sorting explicitly. If this field must stay at K3, the clerk needs a warning before Reset applies a different pass’s price there.

**Frequency.** 2/2 fresh opens through saving, fresh reopening and resaving. In the second run Undo in Grid restored 775 and zero credit while leaving the prices sorted. Redo returned the credit. Sorting before the first visit to App also produced the credit in another fresh session.

**Control.** In a fresh open I skipped only the sort. Reset [left the patron bill and all the totals intact](cases/backcredit31z.png) through reopening. In a separate test I left a proposed price of 40 pending before sorting. Apply inputs warned that the workbook had changed and refused the edit. Reset needed no pending entry and gave no such warning.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh opens, sorting by Pass left the student field showing 775. Reset changed Patron to 45 and gave 730 credit in both saved files. I [reopened the second](cases/reticket38.png) and resaved it. The ticket and prices in [the download](cases/pricesend31r38b.xlsx) were unchanged.
