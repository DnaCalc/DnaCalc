# One more day in the history leaves the queue chart with only its starting point

**Medium · dead end.** A service desk cannot record the fall in its queue by stepping the clock. The queue clears in four steps, but the saved report has four empty readings. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. Open [days151.xlsx](cases/days151.xlsx) in a fresh session. Select Desk!B5. This queue starts with 25 jobs, receives five per hour and handles up to 12 per hour. The separate Actual sheet has 144 daily changes.
2. Switch to Model map. The overview says 151 formulas. Open Desk, click the dot on the right of Waiting and choose Log. Check [25 at tick 0](cases/startrun41y.png).
3. Press S to take a step. Then in the right panel under Worksheets click **Time**. Leave the same scope channel in place. Press **Step** four times, waiting for each tick.
4. Click **Keep on a worksheet**, then File → Save As. Open [the download](cases/stuck41b.xlsx) in a fresh session and inspect Recording!A1:B6 and its chart.

**Observed.** On Desk there is no Step button and S says [“This model has no clock yet. Add time first.”](cases/absent41b.png) On Time the clock is already there. The channel changes from Waiting to B5 and keeps 25 at tick 0. [Steps 1–4 have no readings](cases/resultstuck41b.png). The saved file has Time!B2 at 4 and Desk!B5 at zero. [On reopening](cases/againstuck41b.png) the chart has just one point. Recording!B3:B6 are empty.

**Expected.** It should be possible to step the model and log its selected value together. Each hour takes seven jobs off the queue until it empties, giving 25, 18, 11, 4, 0. The Model map guide in `docs/design/front-end/book/07-model-map.md` describes the same scope at all three levels and says the time bar stays with the whole model. It also limits recording to values on the canvas. The problem is that the only Step button takes the chosen queue off the canvas, while the keyboard denies there is a clock.

**Control.** Open [days150.xlsx](cases/days150.xlsx), which has just one fewer day in Actual. Select Desk!B5, switch to Model map and click Scope. Click the dot on Waiting and choose Log. The clock is on the same map. Four steps give [all five readings](cases/resultrun41c.png), also present in [the saved recording](cases/run41c.xlsx).

**Frequency.** 2/2 fresh opens through S, Step, saving and fresh reopening. Also 2/2 without pressing S, through saving. This happens without a change to the queue or a return to Desk after stepping.
