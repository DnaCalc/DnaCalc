# Adding an order under depot 007 saves it against depot 7

**High · wrong saved destination.** The Board accepts a new order for the depot next to the one chosen. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh session open [delivery.xlsx](cases/delivery.xlsx). Select B2. Paint and Brush have the text code `007`. Roller has the number `7`.
2. Switch from Grid to Board. Under Depot check the counts of two for 007 and one for 7. Click **Lanes from this** under Depot.
3. In the **left** lane, under Paint and Brush, click **+ Card** once. Type `Tiles` without clicking anywhere else. Press Enter once, then Escape.
4. Switch to Grid and select B5. Undo, Redo, Save As and open the download. Check B5 again.

**Observed.** Both headings say 7. The single click opens [two entry boxes that both show Tiles](cases/deldraft.png). On Enter, [only the right lane gains the order](cases/delfinal.png). B5 contains the number 7. Undo removes the new row, Redo brings back 7 and [the reopened file keeps 7](cases/reopeneddep.png). In the saved sheet XML, B2 and B3 are shared strings and B5 is numeric.

**Expected.** Only the lane containing Paint and Brush should gain Tiles. B5 should hold their same text code `007`. The guide in `docs/user/README.md`, “The Board”, describes a card as a row and **+ Card** at the end of a lane as adding a row. Moving an existing order into a lane for 007 did preserve the text in a separate test.

**Frequency.** 2/2 fresh opens through Save As, plus a fresh reopen of the second download. Also seen with Depot as the Across field. The earlier `board-filter.md` concerns selecting a value in Columns and changes no cell. This case uses no filter and writes a different depot to the order.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** Still present in 2/2 fresh opens through Undo, Redo and reopening. Both showed two entry boxes from one click and saved Tiles with numeric 7 in B5.

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh opens a single click under Paint and Brush still [opened two boxes](cases/drafttiled43a.png). Both orders [reopened under numeric 7](cases/opentiled43b.png) after Undo, Redo and Save As.
