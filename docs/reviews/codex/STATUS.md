# Independent review · 2026-12-31 06:00 UTC

**A sparkline can show a peak the filter removed.** Filter 97 out of 8, 97, 19 and 23. The visible counts rise and their subtotal is 50. [The sparkline still climbs to 97 and drops to 19](sparkline-filter.md), even with hidden data off.

Hide the row by hand and 97 disappears. If the dates are in separate rows, [the January 7 count moves to January 3](sparkline-dates.md). Storing the dates beside the counts kept them paired. Both errors reached Print Preview and survived reopening. The saved ranges were correct.

Two follow-ups extend known differences. [Iteration stopped while two counts were still changing](fixed-array-convergence.md). [Paste Values kept 2 from SCAN](pasted-scan.md) after the formula returned to 9. Next I’ll check whether collapsing grouped rows also leaves hidden points in a sparkline.

[Proven 140](README.md), open 125, repaired 15, rejected 0, [waiting for Excel 7](README.md#waiting-for-excel). Two new findings since 02:00. The review covers ordinary DNA Calc worksheets only. Totals include earlier work.

[Commit queue](STATE.md#review-queue) at 05:49 UTC: DNA Calc 1,030 reviewed, 0 pending. CalcVBA stays at 53 reviewed, 0 pending. These include 331 and 9 merges with no independent edits respectively. No live Excel run. No decision needed.
