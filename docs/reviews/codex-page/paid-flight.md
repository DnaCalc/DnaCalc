# Pasting a rate over two due claims overwrites a paid flight hidden by the filter

**High · wrong saved payment.** A clerk updating two outstanding claims to 50 each also changes a payment already made from 925 to 50. The visible subtotal looks correct. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [traina.xlsx](cases/traina.xlsx). Table1 is filtered to Status = Due. Train at 65 and Bus at 40 are visible. Flight, paid at 925, is in filtered-out row 3. F1 sums paid claims and F7 is the subtotal of visible amounts.
2. Select F6, the new rate of 50, and press Ctrl+C. Drag from C2 down to C4 over [the two visible amounts](cases/clsela.png). Copy just the one cell and stay within the existing table.
3. Press Ctrl+V once. Compare F1 and F7. Press Escape, Undo and Redo.
4. Save As, reopen the downloaded file in a fresh session, open the Status filter and choose **Clear Filter From "Status"**. Inspect C3.

**Observed.** The status bar counted three cells during selection. There was no warning about writing to hidden rows. [After paste](cases/clpastea.png) F7 correctly shows 100, but F1 has dropped to 50. Undo restores 925 and Redo overwrites it again. [The saved file](cases/travelb.xlsx) [shows all three claims at 50](cases/flightb.png) once the filter is cleared. The total is 150 instead of 1,025.

**Expected.** Only Train and Bus should change. DNA Calc’s design in `docs/design/front-end/ledger/clusters.md`, CL-04-20 under “Agreements”, says “pasting 1 cell into a filtered selection fills visible cells only”. The warning for writes to hidden rows is also described in `docs/design/front-end/book/02-conceptual-model.md`, “Inline destination label”. A paid claim should keep its historical amount.

**Frequency.** 2/2 fresh sessions through Undo, Redo, saving and reopening. In the first I made the three-row table in a blank book and unticked Paid in the Status filter. The second used the attached starting book. In a fresh control, selecting Visible Cells Only before Ctrl+V refused the paste with “Select one rectangular range of worksheet cells.” In another, selecting C2:C4, using Alt+Q → Visible Cells Only, typing `50` and pressing Ctrl+Enter [kept 925 and gave 100 visible](cases/clenter.png).

**Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** Pasting the single rate again gave 50 paid instead of 925 in 2/2 fresh opens of traina.xlsx. Both times Undo restored 925. Redo, Save As, reopening and clearing the filter left [all three amounts at 50](cases/flightr38a.png). The [refund register](held-refund.md) shows a similar risk with the fill handle or Ctrl+D, without copying anything.
