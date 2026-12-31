# Opening a stopped queue runs the shift again and changes completed jobs from 18 to 6

**High · different results saved without an edit.** Someone receiving a completed six-tick shift can read the wrong throughput and save it back. The original log survives. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [run9b.xlsx](cases/run9b.xlsx). It was saved with 25 jobs, 7 waiting and 18 done at tick 6, after the clock [stopped by its condition](cases/shiftbar9b.png).
2. Stay in Grid on Sheet1. Watch B4 and B5 for eight seconds without touching anything. Then choose Model map and read the tick and counts.
3. Go to Grid → Recording and compare row 8 for tick 6. Return to Sheet1 and use Save As without changing any input. Compare the two downloads.

**Observed.** Just opening the file starts counting. I saw [24 waiting and 1 done](cases/selfrunb.png), then [22 and 3](cases/selfrun2b.png). The map once again says [tick 6, Stopped by its condition](cases/autobarb.png), now with 19 waiting and 6 done. The title says Unchanged. [Recording](cases/rerecb.png) still says 7 and 18. I checked the saved values of B4 and B5 in `xl/worksheets/sheet1.xml`. The original has 7 and 18. The [second download](cases/autorar9.xlsx) has 19 and 6.

**Expected.** The completed run moved 2 × 7 + 4 × 1 = 18 jobs. The second result matches six ticks all at the final rate of 1. A reader should be able to tell that a new run took place. The clock may be designed to restart from zero on opening a file. The fault I see is that a stopped model runs again without any instruction or visible warning in Grid and comes to rest with the same tick and status as the saved run. A static record of the earlier run is available only if the maker knew to keep one.

**To create the starting file.** Open [flow0.xlsx](cases/flow0.xlsx) from a fresh start. Select B4 → Model map. Set Stop when to `Time.Tick=6` and Speed to 1 a second. Put Waiting, Done and Rate on the scope and select Log. Click Step twice. At 11 waiting and 14 done, double-click Rate, replace the line with `Rate = 1` and press Enter. Click Run. Wait for the automatic stop and [check the log](cases/shiftlog9b.png). Select Keep on a worksheet. Check Recording, switch to Sheet1 and Save As.

**Frequency.** 2/2 independent runs from flow0.xlsx through saving, fresh opening, automatic counting and comparison with Recording. Checked a second Save As on the second run. In a control saved paused after two manual steps without Run, the clock reopened at zero and waited for a step.

## Recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`

Reproduced in 2/2 fresh opens of the same run9b.xlsx in Chrome 143. Both times Grid showed [24 waiting and one done](cases/openrerun42a.png) without any edits. After eight seconds, [the stopped map showed 19 waiting and six done](cases/stoprerun42b.png). [Recording still showed 18 done](cases/atrerun42a.png). Both Save As files had identical workbook contents. [The second download](cases/rerun42b.xlsx) has 6 in Sheet1!B5 and 18 in Recording!C8 for tick 6.
