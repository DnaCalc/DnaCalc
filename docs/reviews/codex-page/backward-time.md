# Shortening a tick turns the tank clock backward in the saved recording

**High · wrong saved measurements.** A tank filling at five units per unit of time reaches 31.25 at time 0.75. At that time it should hold 23.75. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. From a blank workbook switch to Model map. Click **Stock…** and create `Level` starting at `20` with a gain of `5`.
2. With Level selected, click **On the scope**. Click the dot on the right edge of the Time block to add it too. Open **Log**. Check that Level starts at 20 and Time at 0.
3. Leave **A tick is** at 1. Click **Step** twice, waiting for the log each time. [Tick 2 shows Level 30 at time 2](cases/timelog0rep.png).
4. While paused, change **A tick is** to `0.25`, press Enter and click **Step** once. Look at [the log](cases/timelog1rep.png).
5. Click **Keep on a worksheet**, switch to Grid, select Recording, Save As and reopen. Inspect [Recording](cases/timebookrep.png) in [the saved workbook](cases/slowclock.xlsx).

| Tick | Recorded time | Recorded level | Time implied by (level − 20) ÷ 5 |
|---|---|---|---|
| 0 | 0 | 20 | 0 |
| 1 | 1 | 25 | 1 |
| 2 | 0.5 | 30 | 2 |
| 3 | 0.75 | 31.25 | 2.25 |

**Expected.** With positive tick sizes each new measurement should be later than the last. The Time worksheet describes time as ticks times the size of a tick. The stock rule in `docs/design/front-end/book/07-model-map.md`, “What remembers”, adds the tick size times the gain. The two must describe the same run. Keeping the first two measurements would put 31.25 at time 2.25. Starting over at the finer interval would give 23.75 at time 0.75. The saved data mix both histories.

**Frequency.** 2/2 fresh starts through saving and reopening. In a [control run](cases/timelog1.png) with 0.25 set before the first step, the levels were 20, 21.25, 22.5 and 23.75. No Undo, sheet insertions or cell errors in these tests.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh models through Save As. The Recording worksheet still showed times 0, 1, 0.5 and 0.75 with levels 20, 25, 30 and 31.25.
