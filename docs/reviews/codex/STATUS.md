# Independent review · 2026-12-31 06:56 UTC

**Paused at the owner's request after the 06:49 round.** The schedule is off. The [checkpoint](STATE.md#resume-here) records where to resume. Production code and master are unchanged.

One new finding since 06:00: [ticking either 7 in a filter selects both](filter-code-ticks.md) when one is a number and one is text. A follow-up showed that [confirming a Wednesday filter without changing it](filter-code-ticks.md#a-wednesday-filter-can-keep-monday) can add the whole year. After changing Wednesday to Monday and choosing Reapply, the subtotal stayed at 40 instead of 29. This happened in 24 of 64 pairs.

Collapsing a group also [left a hidden peak in the sparkline](sparkline-filter.md#a-regular-chart-drops-the-hidden-points). A regular chart dropped the point. This extends the earlier filter result. No live Excel run.

[Proven 141](README.md), open 126, repaired 15, rejected 0, [waiting for Excel 7](README.md#waiting-for-excel). Totals include earlier work.

[Commit queue](STATE.md#review-queue) at 06:49 UTC: DNA Calc 1,031 reviewed, 0 pending. The earlier 53 reviews in the other repository remain unchanged.
