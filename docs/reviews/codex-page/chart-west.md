# Reopening the sales chart gives West the 90 units sold by North

**High · wrong attribution.** The tallest bar changes shops without any change to the sales list. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start in a blank Grid. Paste the following at A1.

   ```text
   Shop	Product	Sold
   East	Pens	20
   West	Ink	10
   North	Glue	90
   South	Tape	50
   ```

2. Drag from A1 to C5. Choose Insert → Insert Column or Bar Chart → Clustered Column.
3. Read the labels below the four bars. Choose File → Save As.
4. In a fresh session open the downloaded XLSX. Compare the chart with the list beside it. The [sample download](cases/shops.xlsx) also starts here.

**Observed.** [Before saving](cases/shopsin.png), each bar has two labels, product above shop. [After reopening](cases/shopsout.png), the heights are still 20, 10, 90, 50 but the labels are East, Pens, West, Ink. The chart puts West under 90 and Ink under 50 although both belong to 10. North, Glue, South and Tape disappear entirely. The cells still show all four correct rows.

**Expected.** A saved chart should keep each pair of labels with its own value. North and Glue should still identify 90. In the downloaded chart XML the category reference covers A2:B5, but its text cache contains only Pens, Ink, Glue and Tape. Even that list differs from the labels shown on reopening.

**Frequency.** 2/2 independent blank workbooks through fresh reopen. With just Product and Sold, [all four labels stayed correct](cases/shopsoutone.png). Also seen with ID, Status and Mark in both Grid and a Notebook displaying the same chart.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh starts through chart creation and a fresh reopen of each download. The 90 bar still changed from Glue at North to West while the list retained West 10 and North 90.
