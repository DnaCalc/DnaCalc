# Printing the school’s rates includes a private fee waiver from another workbook

**High · unintended disclosure.** The PDF intended for all families identifies an account under review and its proposed waiver of 3,500. The clerk has never saved those entries or restored the other workbook. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. Start fresh in a 1440 × 1050 Chrome window. Open [Fee-waiver-review.xlsx](cases/Fee-waiver-review.xlsx). On Cash enter `Review G01` in F12 and `3500` in G12. Press Enter after each. Wait two seconds.
2. Reload the tab without saving. On the recovery notice for the two changes, click **Inspect diff**. Leave the list open.
3. In the same tab open [rates40.xlsx](cases/rates40.xlsx). Switch to App → Winter rates. Use just this one view.
4. Click **Print summary…**. Leave [Summary only · 1 page](cases/offerpublic40x.png) selected. Capture the print output and open the resulting PDF. I used Chrome DevTools `Page.printToPDF` with `preferCSSPageSize` true while this preview was open.

**Observed.** [Page 1](cases/firstpublic40y.png) prints the other workbook’s filename, recovery buttons, “Enter Review G01 at F12” and “Enter 3500 at G12”. The correct four rates start on [page 2](cases/secondpublic40y.png). The recovery bar sits above the preview controls on screen. Nothing in the one-page count tells the clerk that this bar will print.

**Expected.** Only the Winter rates summary belongs in this PDF. The Pages section of `docs/design/front-end/MINI_APPS.md` limits Print to the current page. Even a clerk checking the recovery entries should be able to print another workbook without disclosing those entries.

**Frequency.** 2/2 fresh starts through opening the PDF. In two more fresh runs without clicking Inspect diff, [the filename and change count still printed](cases/firstpublic40b.png), with neither cell entry. Opening rates40.xlsx alone in a fresh browser gave [a blank first page](cases/firstpublic40c.png) and [the same rates](cases/secondpublic40c.png). I checked the PDF text as well as the pages in Chrome. I did not test a physical printer.
