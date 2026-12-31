# Printing a customer quote includes the private cost breakdown from the next pane

**High · unintended disclosure.** The first page of the PDF gives the customer the amounts for wages and rent. The quote itself starts on page 2. Chrome 143, prebuilt page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start a fresh browser at 1360 × 950. Open [quote1.xlsx](cases/quote1.xlsx). The only field added to the App is Quote, E2, calculated as `=SUM(C2:C3)*1.2`.
2. In Grid select B2 and switch to Board. The Private lane has Staff wages 450 and Rent 400.
3. From the top-right view menu choose Side by side with → App. In the right pane choose Print summary… and leave [Summary only · 1 page](cases/quoteviewa.png) selected.
4. Capture the print output as a PDF and open it. I used Chrome DevTools `Page.printToPDF` with `preferCSSPageSize` true while that preview was open. No physical printer or system print dialog was tested.

**Observed.** [Page 1](cases/qp1a.png) contains the Board controls, Private lane and both amounts. [Page 2](cases/qp2a.png) contains the intended App summary. The quote is correct at (450 + 400) × 1.2 = 1,020. There is no indication in the summary that Chrome will include the neighboring view.

**Expected.** “Summary only · 1 page” should give just the App summary. The person who built this App deliberately left the cost items out. Working beside the source list should not add them to the customer's copy.

**Frequency.** 2/2 fresh browser sessions opening the attached file. Also reproduced when creating it from scratch. The workbook has Task, Status and Cost in A1:C1 and the two items above in rows 2 and 3. To make the page, select E2 and use App builder → Create App page → label it Quote → Add selected cell → Run App.

**Grid variant.** In two further fresh books, put Item 5, Invoice `=B1*11` and Private 44888 in A1:B3 and add only B2 as Invoice. Printing with the App alone gave a blank first page and the invoice, without the private value. With Grid on the left and App on the right, both PDFs had 1,293 pages, with [Private 44888 on page 1](cases/pgrid2.png) and [Invoice 55 on page 3](cases/pthree2.png). The exact page count may depend on print settings.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** In 2/2 fresh Board and App sessions the summary still advertised one page. Both PDFs showed [wages and rent on page 1](cases/qp111b.png) and [the quote on page 2](cases/qp211b.png).
