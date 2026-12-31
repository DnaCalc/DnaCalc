# Looking inside a paused queue records a step that never happened

**High · wrong saved measurements and lost history.** A queue that clears seven jobs per tick appears to stop processing jobs on tick 3. Going back to the whole model instead drops the first two readings. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [flow0.xlsx](cases/flow0.xlsx). Select Sheet1!B4, switch to Model map and choose **On the scope** for Waiting. Click **Log**.
2. Leave the clock paused. Press **Step** twice, waiting for each change. Check [the clock at 2](cases/clockruna.png) and [the three readings](cases/waitloga.png) of 25, 18 and 11.
3. In the right panel scroll down to Worksheets and click **Sheet1**. Look at Log again. No edits or clock commands are needed.
4. Click **Keep on a worksheet**. Switch to Grid, check Time and Recording, then Save As. Open the download in a fresh session and inspect Recording.
5. For the return trip repeat steps 1–3 from scratch. Click **Workbook** at top left, check Log, then press **Step** once and repeat step 4.

**Observed.** Selecting Sheet1 [adds a fourth reading](cases/sheetloga.png), 11 at tick 3. [Time still shows tick 2, Running FALSE and two manual steps](cases/recordtime.png). The [saved recording](cases/recordb.xlsx) [includes the extra tick on reopen](cases/reclaterb.png).

On the return trip, Workbook shows the clock paused at 2 with [only tick 2 left in Log](cases/retlog.png). The next real step gives 4. [The resulting file](cases/recorde.xlsx) [reopens with only ticks 2 and 3](cases/reclatere.png).

**Expected.** Moving between the whole map and its worksheet should preserve the same three observations until the clock advances. The Model map guide in `docs/design/front-end/book/07-model-map.md`, “Ports, scope and log”, describes a recording of the values from the time the view opened. An actual third step leaves 25 − 3 × 7 = 4 waiting.

**Frequency.** The extra reading appeared on 4/4 fresh opens. Saved directly from Sheet1 twice and reopened both. Returned via Workbook twice and lost ticks 0 and 1 both times, checked both on Recording and reopened the second. In a fifth fresh session, [three steps without changing the map](cases/reclogc.png) saved all four readings correctly. No Undo, Hold, error cells or changes to the workbook layout were involved.
