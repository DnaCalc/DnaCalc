# Adding one job makes Board count invoice amounts as hours

**High · wrong totals and misplaced entries.** Open work jumps from 5 to 905 hours. The next job lands below the invoices. The original invoices remain intact. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. From a fresh start open [lists.xlsx](cases/lists.xlsx). A1:C4 holds jobs and their hours. Row 5 is blank. A6:C8 holds invoices and their amounts. Both lists are ordinary cells.
2. Switch to Board. Verify [three jobs, with 5 hours Open and 1 Done](cases/list-board.png). Total is set to Hours.
3. Click **+ Card** under Open, type `Check` and press Enter. Give it no hours. Read the lane headings.
4. In the same entry box type `Seal`, press Enter and then Escape. Switch to Grid. Undo twice, Redo twice and use Save As. Open the download and return to Board.

**Observed.** [Board jumps from three rows to seven](cases/list-join.png). It labels the 900 Paper invoice and 500 Ink invoice as hours. Open shows 905 and Done 501. The invoice header becomes a card in a new lane called Status. [Grid has Check in row 5 and Seal in row 9](cases/list-end.png), separated by the invoices. Two Undos restore the gap. Redo and reopening reproduce the mixed list with eight rows.

**Expected.** Adding two jobs without hours should leave 3 + 2 = 5 hours Open and 1 Done. Both jobs should stay together. The Board guide (`docs/design/front-end/BOARD.md`, “Where the cards come from”) describes a plain list ending at the first empty row and an addition using the row below the list. That explains why filling the last gap changes what Board finds. It does not tell someone adding a single job that another list will join it. If the two lists cannot stay separate, warn before consuming that gap.

**Frequency.** 2/2 fresh opens through both entries and the Grid check, plus the original blank workbook in which I also checked history and reopening. With three blank rows at the start, Check and Seal went into rows 5 and 6, leaving one blank row. Board then showed five jobs and the correct totals.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens showed 905 and 501 after adding Check. Seal went into row 9 both times. Reopened the second download and confirmed that the invoice amounts were still counted as hours.
