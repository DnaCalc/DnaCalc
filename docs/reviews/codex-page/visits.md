# Renaming two sheets makes Notebook report fees as visits

**High · wrong figures in a saved report.** A sentence reports 1,290 visits for a branch that had 100. Its linked numbers come from a different sheet after a rename. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start with a fresh blank workbook. Double-click the Sheet1 tab and rename it `North`. Put Day and Visits in A1:B1. In rows 2–4 enter Mon, Tue, Wed with counts 22, 30, 48. In row 5 enter Total and `=SUM(B2:B4)`.
2. Add a sheet called `Fees`. Use the same layout, with Fees in B1 and amounts 82, 300, 908 in B2:B4. Return to North and click B5.
3. Switch to Notebook. Press Escape then M. Enter the following as text and press Ctrl+Enter.

   ```
   # Visits
   We had **{=North!B5}** visits, {=North!B3} of them on Tuesday.
   ```

4. Press B then Enter. Enter `Visits = North!B5` and press Ctrl+Enter. Check [both readings](cases/visitssetup.png). File → Save As, then continue in the same session.
5. In Grid rename North to `North visits`. Check Notebook, then return to Grid, select Fees and rename it `North`. Click B5 and return to Notebook. [Compare the two readings](cases/nfeesb.png).
6. Save As. In Grid undo the last rename and check Notebook. Repeat with Redo. Open [the saved copy](cases/wrongvisitsb.xlsx) in a fresh session and select Notebook.

**Observed.** After the first rename the sentence displays the old addresses as text. After the second it reports 1,290 visits, 300 on Tuesday, with no warning. The formula right below follows the original sheet to `='North visits'!B5` and shows 100 throughout. Undo returns the sentence to bare addresses. Redo and [reopening](cases/northagain.png) both show the fees again.

**Expected.** The Notebook text editor describes the braces as showing a cell’s value. Both references to the same cell should continue to agree when its tab changes name. The count is 22 + 30 + 48 = 100, including 30 on Tuesday. If a link breaks, keep it visibly broken until the author chooses a source.

**Frequency.** 2/2 fresh workbooks through Undo, Redo and fresh reopen. Start from blank to reproduce the changes. In a separate check reopening the step 4 download before the renames blocked the first rename with a message citing dc-971p.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh workbooks through both renames, Undo, Redo and a fresh reopen of each download. The text still showed 1290 and 300, while the adjacent formula followed North visits and showed 100.

## The same loss of a link within one Notebook

**High · repayment advice is 51,000 short over five years.** Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`. This also happens when the user renames a result directly in Notebook. No sheet changes are needed.

1. Open [memo20.xlsx](cases/memo20.xlsx) in a fresh session. Check Van B4 and B5, then select Notebook. The [payment note](cases/fundstart20a.png) says to put aside 1,250 a month. It uses `{=Reserve}`. Available deducts both Instalment and Reserve.
2. Change the name beside `=Van!B5/Van!B4` from Reserve to `BalloonFund` and press Enter. [The sentence now shows the word Reserve](cases/named20a.png). Available follows the change and stays at 13,050.
3. Select the BalloonFund entry. In command mode press B then Enter. Type `Reserve = 400` as a separate allowance and press Ctrl+Enter. Undo and Redo once. Choose File → Save As. Reopen [the saved copy](cases/low20b.xlsx) in a fresh session and select Notebook.

**Observed in 2/2 fresh starts through reopening.** The [saved advice](cases/again20b.png) now says to set aside 400 for the final van payment. Undo returned the word Reserve and Redo restored 400. Available still deducts 1,250 for the van.

**Expected.** The payment is still 75,000 over 60 months. Putting aside 400 a month gives just 24,000. The Notebook guide in `docs/design/front-end/book/06-notebook.md` describes live values in text and says downstream references update on renaming a result. In a fresh control I changed `{=Reserve}` in the sentence to `{=BalloonFund}` after step 2. [The advice stayed at 1,250 after reopening](cases/again20c.png).
