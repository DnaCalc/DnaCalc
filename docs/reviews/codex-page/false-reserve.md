# Notebook shows a rejected 20,000 loan payment as covered by savings

**Medium · misleading loan report.** A borrower can print a review pairing the rejected payment with the savings and interest calculated for 10,000. The worksheet correctly refuses the change. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [memo33.xlsx](cases/memo33.xlsx) in a fresh session. On Terms, [B7 is 10,000, savings are 17,500 and the required reserve is 5,000](cases/savings33a.png). B7 has a custom Stop rule `=AND(ISNUMBER(B7),B7>=0,B7<=B10-B11)`.
2. Switch to Notebook. Check [Extra payment and ReserveCheck](cases/basecap33b.png). Open Extra payment, press Home, Down four times, then Enter. Wait for [the validation refusal in the status bar](cases/refcap33a.png). Press Tab.
3. Choose File → Save As. Click the **Loan review** heading. Compare the payment shown with the savings left and the reserve check. Capture the page as a PDF. I used Chrome DevTools `Page.printToPDF` with `preferCSSPageSize` true, then opened the PDF in Chrome.
4. Open [the saved workbook](cases/reserve33b.xlsx) in a fresh session and check Terms B7 and Notebook.

**Observed.** [After Save As](cases/statement33a.png) the download message has replaced the warning. Extra payment shows 20000. [The PDF](cases/posted33b.png) also shows 20000, “Covered”, 7,500 left in savings and 2,560.49 interest. [Grid](cases/regrid33b.png) and [the reopened Notebook](cases/backcap33b.png) both show 10000 for the same results.

**Expected.** A rejected choice should revert to the amount the calculations used, or remain visibly marked as rejected wherever it appears. The largest permitted payment is 17,500 − 5,000 = 12,500. The 7,500 left is 17,500 − 10,000. The displayed 20,000 exceeds all the savings by 2,500.

**Frequency.** 2/2 fresh opens through refusal, Tab, Save As, PDF and fresh reopen. All 102 values checked in each saved repayment schedule agreed with the 10,000 payment.

**Control.** In a third fresh session press Down three times to choose 12500. [The PDF](cases/posted33c.png) and [reopened Notebook](cases/backcap33c.png) agree on the payment, 5,000 left and 2,502.71 interest. A later switch to 5000, Undo and Redo kept the displayed payment and savings in step.
