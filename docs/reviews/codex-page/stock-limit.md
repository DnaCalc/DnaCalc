# Apply inputs accepts six sold against four in stock and refuses ten against twelve

**High · invalid sale saved despite a Stop rule.** When both fields change together, the App checks Sold against the previous stock. The reverse mistake blocks legitimate sales. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh page use File → Open for [stock.xlsx](cases/stock.xlsx). Sheet1 has Stock 8 in B1, Sold 2 in B2 and Left `=B1-B2` in B3. Check Data → Data Validation → Data Validation… for B2. It allows whole numbers between 1 and `=$B$1`, with a Stop alert. Cancel.
2. Switch from Grid to App. Replace Stock with `4`, Tab to Sold, replace it with `6` and press Tab. Click Apply inputs once.
3. Switch to Grid and choose Data → Data Validation → Circle Invalid Data. Save As and open the download in a fresh page. Repeat Circle Invalid Data.
4. Open the original again. In App try `12` and `10` together. As a control, discard those drafts and try changing only Stock to 4, Apply inputs, then Sold to 6 and Apply inputs again.

**Observed.** The [App accepts 4 and 6](cases/stock.png), leaving −2. The [reopened sheet circles Sold](cases/afterstock.png) and still has the Stop rule. Undo and Redo in App move both fields together and reproduce the negative balance. The App [refuses 12 and 10](cases/reject.png) and leaves the old balance of 6. Applying Stock 4 first correctly blocks the later sale of 6.

**Expected.** A single submission should enforce the upper limit in that submission. With 4 in stock, refuse 6 and keep both original values. With 12 in stock, accept 10 and leave 2. The App's own separate-entry result and Grid's invalid-data check agree. This uses two existing cells, an absolute reference and literal quantities. There is no table expansion, relative reference or formula entered in Sold.

**Frequency.** Both wrong decisions in 2/2 fresh opens of the attached book, plus the invalid acceptance when creating the book. Checked history on creation and XLSX persistence on one fresh open.

To make the example from blank, enter the three rows above and the B2 rule. Select B1, open App builder, create a page and use Add selected cell with label Stock. Repeat from Grid for B2 (Sold) and B3 (Left) on the same page. Switch input mode to apply together, then Run App.

**Recheck on `8404e2875`.** Two fresh opens of stock.xlsx still accepted 4 and 6 together. Grid [circled the invalid 6](cases/st8.png) and a fresh open of the saved copy still showed −2 left. One of those sessions also refused 12 and 10 together before I discarded those drafts.
