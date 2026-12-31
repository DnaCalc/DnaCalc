# Model map saves a tank’s held readings as queue counts in a new workbook

**High · wrong data saved across workbooks.** The queue has 270 items. Its worksheet recording says 30, a water level from the preceding workbook. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh browser session, switch a blank workbook to Model map. Use **Stock…** to create `Level`, starting at `20` with a gain of `5`.
2. Click **On the scope** for Level, then **Log**. Click **Step** twice, waiting for each tick. Check 20, 25 and 30. Click **Hold** to freeze this trace.
3. Click **File → New** in the same window. Switch the new book to Model map and create a stock named `Queue`, starting at `250` with a gain of `10`. Leave the scope as it appears.
4. Click **Step** twice, waiting between clicks. Compare the [Queue block at tick 2](cases/newqueue.png) with [the log headed Queue](cases/heldlog.png).
5. Click **Keep on a worksheet**, switch to Grid and click Recording. Save As and open the download in a fresh session. Check Recording again.

**Observed.** The second stock uses Sheet1 B2, as did the tank. The name over the held measurements changes to Queue. The second workbook gets [a recording of 20, 25 and 30](cases/savedqueue.png) for ticks 0, 1 and 2. [The saved file](cases/heldqueue.xlsx) contains those numbers under Queue, though the block displayed 250, 260 and 270.

**Expected.** The guide in `docs/design/front-end/book/07-model-map.md`, “Ports, scope and log”, describes Hold as freezing the picture and Keep as writing the recording. If a held trace stays in the window, its measurements must stay identified as Level from the first book. A recording labeled Queue must instead follow 250 + 10 × tick. Neither model had a row inserted or a block moved.

**Frequency.** 2/2 fresh starts through reopening. Repeating the steps with Hold off [recorded the correct counts](cases/queuelog.png) and wrote them to Recording.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4` · no longer reproduced.** In 2/2 fresh starts the new workbook had no open scope. After the two Queue steps I chose On the scope and Log. Both [the log](cases/queue11logb.png) and [the reopened recording](cases/goodq11a.png) showed Queue at 250, 260 and 270.
