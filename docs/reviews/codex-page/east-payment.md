# Renaming a Notebook payment to West leaves 878.50 assigned to East

**High · wrong saved and printed payment schedule.** Notebook shows the correction, but the worksheet it created still labels the amount East. Both branch schedules balance to the cent. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [payout34.xlsx](cases/payout34.xlsx). On Pay select B2. Each branch’s payment uses `SUMIF` on the labels and values in Notebook!A2:B3. Check East 878.50, West 0, South 740 and the zero difference in B6.
2. Switch to the Notebook view. Click [the name East](cases/beforepay34a.png) to the left of `=7*125.5`. Replace it with `West` and press Enter. Check [West and the updated Total formula](cases/renamed34a.png).
3. Return to Grid. Open the **Notebook worksheet** and select B2. Compare the name box with A2. Switch to Pay and press F9.
4. Use File → Save As. Open [the download](cases/sent34b.xlsx) in a fresh session. Compare Notebook with Pay. On Pay press Ctrl+P and check the branch amounts. I also captured the print output using Chrome’s Print to PDF.

**Observed.** [B2 is named West while A2 still says East](cases/west34b.png). On reopening, [Notebook](cases/notepay34b.png) shows West 878.50 and `=West+South`. [Pay](cases/againpay34b.png) and [the PDF](cases/finalpay34b.png) both allocate the 878.50 to East and zero to West. The total is 1,618.50 and Check is zero. The sums are correct for the labels that remain in the file.

**Expected.** The label that Notebook generated for this result should follow the rename, or the user should be told that the worksheet still identifies another branch. The placement rule in `docs/design/front-end/book/02-conceptual-model.md` describes the label, formula cell and defined name that Notebook creates together. Nobody edited that label. West should receive 7 × 125.50 = 878.50 and South 4 × 185 = 740. East should have zero.

**Frequency.** 2/2 fresh opens through saving, fresh reopening, resaving and PDF inspection. In the first run Undo and Redo in Grid changed the name box to East and back to West. A2 and the payments stayed the same.

**Control.** In a fresh run I made the same rename and changed only A2 on the Notebook worksheet to `West` in step 3. [The saved copy](cases/sent34c.xlsx) and [its PDF](cases/finalpay34c.png) assign 878.50 to West and zero to East. No payment formula changed.

To build the starting example, rename the first sheet Pay, then enter `East = 7*125.5`, `South = 4*185` and `Total = East+South` in Notebook. Tick **Show the worksheet Notebook**. This produces the labels in A2:A4. On Pay, A2:A4 are East, West and South. B2 is `=SUMIF(Notebook!A2:A3,A2,Notebook!B2:B3)`. B3 and B4 use the same two ranges with A3 and A4 respectively. B5 adds the payments and B6 subtracts the named Total from B5.
