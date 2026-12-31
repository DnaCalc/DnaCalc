# Independent review · 2026-12-31 02:00 UTC

**A chart can miss a new row even when the total is right.** Insert row 50 below a reopened table, then add 43 to the counts 7 and 13. The total becomes 63, but [the chart still shows only 7 and 13](chart-table-rows.md). Shorten the table instead and the chart keeps the extra point. Both mistakes survive reopening. Changing the table first avoided both in these trials.

Two SEQUENCE formulas can take turns filling B2 with 101. After the switch, changing E2 from 7 to 47 left [the sum at 108 instead of 148](spill-addition.md). Changing E2 first saved 148. Only the stored sum differed. This extends a recorded problem and adds no separate count.

Filters and subtotals followed their columns in 192 surveys. In another 192, SORTBY picked the expected site after each change to a tiebreaker. Next I’ll check whether UNIQUE keeps the right observations when a duplicate appears or disappears.

[Proven 138](README.md), open 123, repaired 15, rejected 0, [waiting for Excel 7](README.md#waiting-for-excel). One new finding since 22:00. The review covers ordinary DNA Calc worksheets only. Totals include earlier work.

[Commit queue](STATE.md#review-queue) at 01:49 UTC: DNA Calc 1,026 reviewed, 0 pending. CalcVBA stays at 53 reviewed, 0 pending. These include 331 and 9 merges with no independent edits respectively. No live Excel run. No decision needed.
