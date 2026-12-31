# A blank last row lets the school record 7,500 against a payment limit of 6,500

**High · invalid payment saved.** A typing mistake leaves a family with a credit of 1,990.15. The same entry in Grid stops at the amount field. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. Open [endgap40.xlsx](cases/endgap40.xlsx) in a fresh session. On Cash, Payments covers A1:D10. [Only the last row is empty](cases/endgap40.png). G03 has a bill of 6,500 and a receipt for 990.15. The custom Stop rule on D2:D10 is `=IF(B2="G03",D2<=6500,D2<=9999)`.
2. Switch to App → Payments desk. Enter [slip N01, account G03, method Bank, paid 7500](cases/draftsingle40a.png). Click Submit once. Choose Statement and check G03.
3. Switch to Grid → Cash and choose File → Save As. Open [the download](cases/single40b.xlsx) in a fresh session. On Cash select L6. Choose Data → Data Validation → Circle Invalid Data. Check D10 and I4.

**Observed.** The form [confirms row 9](cases/postedsingle40a.png). [The statement](cases/billsingle40a.png) reports 8,490.15 received and −1,990.15 due. [Grid circles D10](cases/auditsingle40b.png) on reopening. The table still ends at row 10, the rule still covers D10 and both B9 and B10 say G03.

**Expected.** Refuse the payment, keep the draft and leave 5,509.85 due. The rule caps each individual G03 payment at 6,500. The entry form section of `docs/design/front-end/MINI_APPS.md` says refused entries stay in the field and no row is added. In a fresh open I entered N01, G03 and Bank in A10:C10 one cell at a time. Grid [refused 7500 in D10](cases/refused40.png). I pressed Escape and entered 5509.85, which [settled the bill](cases/balance40.png).

**Frequency.** 2/2 fresh opens through saving and a fresh audit of each download. Also 2/2 on [the cleared register](cases/simple40.xlsx), where all nine payment rows start empty. In that case the 7,500 left a credit of 1,000. Undo cleared the receipt and Redo restored it in the first run.

**Comparison.** [This copy of the cleared register](cases/filled40.xlsx) has a single payment for G04 in row 10. Repeat step 2. The form must extend the table to take the next payment. It [refuses 7,500](cases/postedoverpay40c.png). Changing only Paid to 6500 [works](cases/allow40c.png). The downloaded table and rule both extend to row 11 and G03 owes zero.
