# What-if shows a 4,000 monthly payment as 400 beside the correct chart

**High · misleading comparison.** A borrower copying the table could budget one tenth of the monthly payment. The worksheet and the saved case retain the full amount. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Start a fresh session. Open [cap10.xlsx](cases/cap10.xlsx). Use a desktop window 1,330 CSS pixels wide at normal browser zoom. Leave the saved worksheet zoom at 150%.
2. Switch from Grid to What-if. Leave the table and picture visible together. Compare the B9 row of the saved Cap case with the figure for Cap on the right. B9 is the monthly payment including the fee.
3. Select Cap in the picture. If needed, move the small horizontal scrollbar under the comparison table all the way left. Read the sentence above the table and the B9 row. Move the same scrollbar all the way right. Compare the Total row under Now with the sentence.
4. Choose Enter in cells for Cap and inspect B9 in Grid. Undo and Redo.

**Observed.** On opening What-if, the column heading reads “Ca” and the monthly amount looks exactly like **400**. [Selecting Cap](cases/capfig10.png) shows 4000 above the table and in the picture while the table still shows 400. You try covers the last zero. [Scrolling right](cases/capdiff10.png) restores 4000 but hides the leading 4 of the current total, leaving **41972.1405** in place of 441972.1405. Neither clipped number has an ellipsis or other warning. The scrollbar moves just 16 pixels.

**Expected.** The visible amounts in the comparison should agree with the picture, sentence and worksheet. For a price of 322034, [Grid confirms](cases/capmonthly.png) 3925 + 75 = 4000. A partial number that looks complete is unsafe to copy.

**Frequency.** 3/3 fresh opens of the supplied file through comparing both scroll positions. In one I also applied Cap and checked Undo and Redo, which correctly changed the price back to 350000 and then to 322034.
