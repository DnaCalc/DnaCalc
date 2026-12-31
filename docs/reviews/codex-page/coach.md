# After a sort, applying a saved coach quote erases the catering formula

**High · lost formula and wrong saved budget.** A school event that is 100 over budget appears to have 3,800 left. Increasing the headcount no longer adds any meal costs. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [coach28.xlsx](cases/coach28.xlsx). In Grid, B2 is Transport at 1,200. B3 calculates Catering as `=E$2*E$3` for 60 guests at 85. Switch to What-if and click **Coach** in the picture. This case was made by trying 1450 for Transport and choosing Keep. [It shows −100 left](cases/fare28a.png). Leave the worksheet unchanged.
2. Switch to Grid. Open the Item arrow in A1 and choose **Sort A to Z**. Select B2 and choose File → Save As.
3. Open [the sorted copy](cases/reordered28b.xlsx) in a fresh session. Select B2. [Catering is now here](cases/sortedmeal28b.png) and Transport is in B4. Switch to What-if, click Coach in the picture, then **Enter in cells**.
4. Return to Grid, select B2, click Undo once and Redo once. Save As. Open [this download](cases/posted28b.xlsx) in a fresh session. Change Guests in E2 from 60 to 65 and check B2, B4 and E6.

**Observed.** The sort preserves the catering calculation and the 7,850 total. The Coach scenario still specifies B2 = 1450 in `xl/worksheets/sheet1.xml`. What-if [shows B2 as an extra input](cases/reassigned28b.png) and offers 3,800 left without warning that applying Coach will replace a formula. [Undo restores the calculation](cases/undoposted28a.png). Redo and [reopening leave a fixed 1,450 for Catering](cases/bill28b.png) and the original 1,200 for Transport. [Five more guests cost nothing](cases/more28b.png).

**Expected.** The What-if section of `docs/user/README.md` describes inputs as numbers that formulas read. If a saved input now points at a calculation, the user needs warning before losing it. For the intended quote, 1,450 + 60 × 85 + 1,550 = 8,100 against 8,000. With 65 guests the cost should be 8,525. [How Excel handles the sort](excel-questions.md) is unverified. The fault here is offering to enter the saved quote over an unrelated formula without identifying that loss.

**Frequency.** 2/2 fresh starts through both downloads, fresh reopening and changing Guests. In a third fresh session I skipped the sort and applied Coach directly. That changed Transport to 1,450, left −100 and [gave −525 after adding five guests](cases/more28c.png). Unlike [a pending trial after deleting a row](fare.md), the problem travels in the saved workbook with no live trial.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh runs, Coach gave −100 before the sort and 3,800 after reopening the sorted book. Enter in cells again replaced the Catering formula. Both runs included Undo, Redo and reopening. [Increasing Guests to 65](cases/more28r38a.png) still left 3,800 in each. See [the second saved budget](cases/posted28r38b.xlsx).
