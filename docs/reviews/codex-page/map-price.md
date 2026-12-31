# Adding Price leaves revenue at zero while the same formula in a second block gives 2,125

**High · wrong saved revenue.** Someone completing a sales model can supply a missing price and still report no income. Checking the calculation in another block gives a different answer. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Start a fresh blank workbook and choose Model map. In **Add block**, type each of the following separately and press Enter after each line. Wait for each new block to appear.

   ```text
   Units = 17
   Revenue = IFERROR(Price*Units,0)
   Price = 125
   Check = IFERROR(Price*Units,0)
   ```

2. Compare [the values and wires](cases/bothquote35x.png). File → Save As. Open [the download](cases/twoquote35y.xlsx) in a fresh session. Select Grid B3 and press F9.
3. Switch to Model map. Double-click Revenue. [Leave the line exactly as shown](cases/linequote35x.png) and press Enter. Use Undo, then Redo.

**Observed.** [Grid still shows zero revenue](cases/savedquote35y.png). [Both blocks display the same formula](cases/openquote35y.png), but only Check has a wire from Price. Check shows 2,125. The worksheet XML contains `IFERROR(_xleta.Price*Units,0)` in B3 and `IFERROR(Price*Units,0)` in B5. The difference is invisible in the formula bar. Confirming the unchanged line [connects Price and gives 2,125](cases/updatedquote35x.png). Undo takes revenue back to zero and Redo restores 2,125.

**Expected.** Zero is a useful fallback while Price is missing. Once it is present, both calculations should give 125 × 17 = 2,125. The Model map section of `docs/user/README.md` uses Price and Revenue to explain how a formula reads a named block. If Price has a different meaning in the first formula, the view should make that distinction clear before someone relies on the total.

**Frequency and controls.** 2/2 fresh blank workbooks through save, fresh reopen, F9, confirming Revenue, Undo, Redo and [saving again](cases/changedquote35x.xlsx). In one fresh control, entering Price before Revenue gave 2,125 in [both saved results](cases/early35.xlsx). In another, keeping the original order and using UnitPrice throughout [gave two matching totals](cases/bothquote35c.png) through [save and reopen](cases/twoquote35c.xlsx).

Price is also a function name. I am unsure whether preserving that meaning internally is deliberate. The fault for the person using the map is that two identical displayed calculations disagree and accepting an unchanged line alters the saved revenue. Related tracker entry dc-62ywo covers defining the name and formula in one change. Here each block is added in a separate change, with the price between the two calculations.
