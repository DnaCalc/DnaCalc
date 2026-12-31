# A long packing reference cuts every freight charge off the printed schedule

**High · incomplete invoice breakdown.** A customer gets a total of 4,875 and a schedule ending at Rate. The charges for all three tickets are missing from the PDF. The workbook keeps them. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [dispatch10.xlsx](cases/dispatch10.xlsx) in a fresh session with a 1,330 × 970 browser window. Grid has one table of three shipments. F2 contains a 58-character packing reference. J2:J4 multiply the case counts by the rate. L2 sums Freight.
2. Switch to App alone. Choose **Print summary…** and **Full schedule · +1 page**. [Scroll the schedule to the right](cases/widepkrb.png) to see the individual charges.
3. With the preview open, capture the print output as a PDF and open it in Chrome. I used DevTools `Page.printToPDF` with `preferCSSPageSize` true. Inspect all pages.
4. As a control open the original in a fresh session, shorten only F2 to `PKG01` and repeat.

**Observed.** Chrome produced three pages. The first is blank, the [summary](cases/freighttotala.png) gives 4875 and the [last page](cases/badpk.png) stops cleanly at Rate. No Freight heading, 3000, 1250 or 625 appears on the schedule. The preview’s horizontal scrollbar has no equivalent in the PDF. [With the shorter reference](cases/normalpk.png) all three charges appear beside the rates.

**Expected.** Full schedule should carry every column offered in the preview or warn that the printed schedule will be incomplete. The charges are 120 × 25, 50 × 25 and 25 × 25. Their sum is 4,875. One ticket’s reference should have no bearing on which charges the recipient sees.

**Frequency.** 2/2 fresh opens of the attached workbook, once leaving the preview at the left and once scrolling right before printing. The short-reference control passed once. I also saw missing columns in a 65-ticket schedule. Tested Chrome PDF output only.
