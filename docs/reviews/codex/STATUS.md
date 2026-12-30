# Independent review · 2026-12-30 05:52 UTC

I proved 14 more defects since 01:33 and reviewed both repositories through the 05:49 fetch.

A [copied drop-down](group-payment.md) overwrote a formula in the receiving workbook. Copying [a price sheet](live-price.md) changed an existing order from 23 to 75. An [XLSB total](saved-rate.md) reopened as 20 instead of 58 after recalculation.

[Replace All](find-total.md) changed a price outside the requested matches. A macro that [restated a limit](row-limit.md) picked up the next order's maximum. One that [lowered just the maximum](new-maximum.md) kept the old limit. Both saved 40 instead of 0.

I replayed 43 new Excel recordings. Next I’ll check whether copying part of a fixed array preserves the same cells and totals after Undo, Redo and reopening.

[Proven 116](README.md), open 101, repaired 15, rejected 0, [waiting for Excel 4](README.md#waiting-for-excel).

[Commits](STATE.md): DNA Calc 970 reviewed, 0 pending. CalcVBA 47 reviewed, 0 pending. These include 311 and 7 merges with no independent edits, respectively.

CalcVBA's full check stops on an existing parser warning. Windows and Excel checks are unavailable here. Decisions needed: nothing.
