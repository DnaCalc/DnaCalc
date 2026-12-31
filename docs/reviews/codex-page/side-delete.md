# Clicking one cost beside Board and pressing Delete clears nine orders

**High · unintended data loss.** The name box says C12, but the selection includes eight costs above it. The saved total becomes 0 instead of 360. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`, 1250 × 628 CSS pixel viewport, default ribbon and 100% zoom.

1. In a fresh page open [orders.xlsx](cases/orders.xlsx) and click A1. To build it from blank instead, put Task, Status and Cost in A3:C3. In rows 4–12 enter Order 1 through Order 9, Doing for each status, and 10 through 90 in tens for costs. In E3 enter `=SUM(C4:C12)`. Click A1.
2. Open the Grid menu at top right. Choose Side by side with → Board. Leave Board active, with no ribbon. [Starting position](cases/tasks0.png)
3. In the left Grid, press the left mouse button in the centre of the 90 in C12. Keep the pointer still for about 130 ms, then release at exactly the same point. In this window the point was (186, 294). No modifier or drag.
4. Check the selection, then press Delete on this test book. Check E3. Undo the deletion and Redo it. Use File → Save As and reopen the download.

**Observed.** As Grid becomes active, the ribbon appears and the sheet moves down underneath the stationary pointer. The [selection now spans C4:C12](cases/tasks1.png), even though the address box reads C12. The status shows Count 9 and Sum 450. [Delete clears every cost](cases/tasks2.png). Undo restores all nine, Redo clears them again. The reopened book still has the SUM formula but all nine costs are blank and the result is 0.

**Expected.** A click without movement selects only the cell pressed. Clearing C12 should leave 10 + 20 + … + 80 = 360. An ordinary click once Grid already has focus selects just one cell.

**Frequency.** 2/2 fresh books and 1/1 fresh open of the attached case at 130 ms between press and release using Chrome's pointer events. A separate faster ChromeDriver Element Click selected only C12 and left 360. Checked Undo/Redo on the two new books and reopen on the attached case. Also saw the selection extend eight rows with Grid beside Model map.

**Replay.** From the page lane, run `python3 findings/cases/replay-clicks.py side ../bundle/calc-page` with the supplied Chrome environment. The [replay](cases/replay-clicks.py) opens orders.xlsx and sends a stationary click. A separate verification run printed Count 9 and E3 = 0. It does not save over the file.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** A stationary 130 ms click at (186, 294) selected all nine amounts in 2/2 fresh opens of orders.xlsx. Delete reduced E3 to zero both times.
