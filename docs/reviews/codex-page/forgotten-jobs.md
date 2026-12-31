# Undo restores the queue block but leaves 11 jobs missing from the shift

**High · wrong counts saved.** After undoing a change to a paused queue, the operator sees an empty backlog. The log has also lost the 11 outstanding jobs. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [flow0.xlsx](cases/flow0.xlsx). On Sheet1 select B4 and switch to Model map. The queue starts with 25 jobs and can process seven per tick.
2. Open Scope. Click the dots on the right edges of Waiting, Done and Total, in that order. Select Log. Click Step twice, waiting for each tick. Leave the clock paused. Check [11 waiting, 14 done and 25 total](cases/prior15x.png).
3. With Waiting selected, click **Make it forget**. Then click the Undo arrow once. Check the clock, Waiting and the entry for tick 2 in Log.
4. Click Step once. Choose Keep on a worksheet. Switch to Grid → Recording, select D5 and use File → Save As. Open [the download](cases/kept15y.xlsx) afresh and check Recording rows 4 and 5.

**Observed.** Undo brings back [the double border and “gains -Moved”](cases/return15x.png) at the same tick. Waiting is zero. [The log and Undo confirmation](cases/returnlog15y.png) show that even the reading at tick 2 has changed. [The saved recording](cases/backlog15y.png) has zero waiting and 14 done at both ticks 2 and 3. The operator can finish the shift believing the whole queue is clear.

**Expected.** Undo should return to the paused state. Each job removed from Waiting goes into Done, and there are no arrivals or cancellations. Tick 2 must still have 25 − 2 × 7 = 11 waiting. At tick 3 there should be 4 waiting and 21 done. [The control](cases/backlog15z.png) with step 3 omitted kept all 25 through saving and reopening.

**Frequency and recovery.** 2/2 fresh starts through saving and reopening. In another fresh run Redo, Undo and F9 left Waiting at zero. Start followed by three steps recovered the correct counts in this fixed-rate example. This restarts the run and clears the old log. Unlike [Undo after a clock step](undo-step.md), Undo here acts on the block edit and the tick stays at 2.
