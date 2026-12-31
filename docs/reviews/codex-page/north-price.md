# Printing East deliveries includes North’s private price on the notes page

**High · unintended disclosure.** A clerk sending a collection list to one depot can include a different depot’s pricing instructions. The order list itself looks right. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [deliver33.xlsx](cases/deliver33.xlsx) in a fresh browser. In Grid, Deliveries has four tickets. D2 has a note about collecting 175 for T01. D3 has a note about a private unit price for T02.
2. Open the filter arrow on **Depot**. Untick North and choose OK. Check that [only East tickets T01 and T03 remain](cases/fltdep33a.png).
3. Press Ctrl+P. Leave **Print Active Sheet** selected and tick **Print notes at end of sheet**. Check [the preview](cases/printdest33a.png) and both pages of the output. I used Chrome DevTools `Page.printToPDF` with `preferCSSPageSize` true while the preview was open, then opened that PDF in Chrome.

**Observed.** [Page 1](cases/printed33a.png) shows East’s 7 units for 175 and 4 for 100. [Page 2](cases/private33a.png) includes the expected instruction for T01, then “T02 - North gets a private price of 15 per unit”. Row 3, including the cell the note refers to, is filtered out. There is no warning beside the print option about hidden tickets.

**Expected.** When preparing a list for one depot, the clerk needs the collection instructions for the tickets on that list. Omit notes belonging to filtered-out rows or clearly flag that they will be included. This is a disclosure risk even if another spreadsheet also prints those notes. I have not verified Excel’s convention.

**Frequency.** 3/3 fresh opens through the two-page PDF. In the second run, close preview, Undo, Redo, Save As and reopen [the download](cases/eastonly33b.xlsx) in a fresh session. The filter and print setting survived and [North’s price still printed](cases/private33b.png). In the third run I then closed preview, selected A1:D2 and chose [Print Selection](cases/onlyt0133c.png). This time [only T01’s note printed](cases/onetime33c.png). This control leaves D3 outside the print range entirely.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** Both fresh opens still gave [East alone on page 1](cases/printed33r37a.png) and [both instructions on page 2](cases/private33r37a.png). I checked the second PDF’s text as well.
