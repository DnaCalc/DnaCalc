# Sorting old shifts can replace a pending 1,100 payment with 742.80

**High · wrong saved payment.** A clerk enters an agreed amount in the App. Sorting the tickets already on file removes that field from the draft. Submit accepts the rest and the bank list comes out 357.20 short. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [second15.xlsx](cases/second15.xlsx) in a fresh session. In Shifts, Pay normally rounds Gross to cents. W03 and W08 have agreed payments of 1,000 and 900 instead. W08 is last. The current amount due is 2,872.90.
2. Switch to App → Time. Enter ticket `W09`, status **Due**, crew **East**, day `2027-01-03`, start `09:00`, finish `17:30`, break `30` and pay `1100`. Tab out of Pay. Leave [the filled form](cases/wagein15a.png) unsubmitted.
3. Switch to Grid. Open the Ticket heading’s arrow in A1 and select **Sort Z to A**. W01, whose pay uses a formula, is now last. Select K9 and return to App.
4. Look at [the same draft](cases/wageout15a.png). Click Submit once. Switch to Grid and check K10 and N6. Save As, then open [the saved workbook](cases/wage15b.xlsx) in a fresh session and check Grid and Notebook.

**Observed.** Every entry except Pay survives the sort. The field and the 1,100 disappear without warning. The App [confirms row 9](cases/wagepost15a.png). [On reopening](cases/wageagain15b.png), K10 is `=ROUND(J10,2)`. It pays eight hours at 92.85, or 742.80. [Notebook lists W09 fourth](cases/wagebank15.png) and asks to transfer 3,615.70 in all.

**Expected.** Sorting previous tickets should preserve an amount already entered for a new ticket. If a fixed payment cannot be accepted, the clerk needs a refusal with the draft intact. In a fresh control without the sort, [Submit refused the override and kept 1,100](cases/wagepost15c.png). Entering 1,100 in K10 in Grid after reopening gave [the agreed bank list](cases/wageok15.png) of 900 + 972.90 + 1,000 + 1,100 = 3,972.90.

**Frequency.** 2/2 fresh opens through submission, saving and reopening. In the second run Undo removed the shift and Redo restored the short payment. Unlike [the sale missing its calculation](uncharged-sale.md), this column has a working table formula. The loss is a figure already typed into an offered field.
