# AutoSum puts both crews’ wages on the Desk statement and overstates pay by 1,767.88

**High · wrong saved and printed payroll.** The three shifts on the statement cost 1,582.51. The bold total underneath is 3,350.39. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. Open [deskonly37.xlsx](cases/deskonly37.xlsx) in a fresh browser. On Shifts the Crew column of Table1 is filtered to Desk. S04, S03 and S06 are visible. L9 checks visible pay using `=SUBTOTAL(109,Table1[Pay])`.
2. Click the empty cell I8 immediately below Pay. Press **Alt+=** and accept [the proposed formula](cases/draft37b.png) with Enter. Click I8 and compare it with L9.
3. Choose File → Save As. Open [the download](cases/sumrow37b.xlsx) in a fresh browser and check I8 and the Crew filter again.
4. Select A1:I8, press Ctrl+P and choose **Print Selection** and **Landscape Orientation**. Inspect the total. I also captured the preview with Chrome DevTools `Page.printToPDF`, using `preferCSSPageSize` true.

**Observed.** AutoSum proposes `=SUM(I2:I7)` and makes it the table's Total Row. [After reopening](cases/after37b.png) the formula still adds the three hidden Dock shifts, 548.00 + 535.63 + 684.25. [The one-page PDF](cases/deskpay37.png) lists just Desk but charges both crews.

**Expected.** The total for the filtered table should be 548.50 + 496.63 + 537.38 = **1,582.51**. DNA Calc's `docs/design/front-end/book/04-classic.md` describes filtered SUBTOTAL for Alt+=. In `docs/design/front-end/ledger/clusters.md`, CL-04-08 expressly calls for SUBTOTAL below a filtered table. The arithmetic of SUM itself is correct. The fault is the choice of formula.

**Control.** After step 2, open I8's dropdown and choose **Sum**. This gives [`=SUBTOTAL(109,[Pay])` and 1,582.51](cases/rightsum37a.png). The same selection [prints correctly](cases/deskright37.png).

**Frequency.** 3/3 fresh opens through the wrong total and Save As. I reopened two of those downloads and checked the PDF from each. Both had the same excess. In the third run the first Undo reversed Table AutoExpansion and left the formula. A second Undo cleared I8. Two Redos brought back the wrong total and the Total Row.
