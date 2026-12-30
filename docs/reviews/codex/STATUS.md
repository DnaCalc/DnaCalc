# Independent review · 2026-12-30 22:00 UTC

**A copied worksheet can still count birds from the original.** When a table and another tab share a name, [a formula using both](copied-bird-count.md) showed 107 instead of 129 after I changed the copy. Editing only the original then changed the copy to 141. [Pasting a table](copied-bird-count.md#a-pasted-table-passes-the-mistake-to-new-rows) can pass the same mistake to new rows. Giving the tab a different name avoided both failures.

Classic's Fill Down repeated a [known difference](../../../crates/calc-host/tests/fixtures/engine/ms-fillrows-two/excel.json) on filtered rows. The two visible counts added up to 34 instead of the recorded Excel result of 66. Colour and icon filters kept the expected rows in 192 surveys.

**Two questions need Excel for Windows.** Selecting [the first hour of December 31](excel-questions/midnight-filter.md) kept a sighting at 23:59:59.741, giving 8 instead of the predicted 1. A [hidden table total](excel-questions/hidden-total.md) came back as 10 after I moved one cell and 107 after I moved the whole column. Neither counts as a proven defect.

I checked date filters from year to second. Next I’ll check whether filters and subtotals follow their columns when a column moves.

[Proven 137](README.md), open 122, repaired 15, rejected 0, [waiting for Excel 7](README.md#waiting-for-excel). Totals include earlier work. Since 18:19 UTC the review covers ordinary DNA Calc worksheet features only.

[Commit queue](STATE.md#review-queue) through 21:56 UTC: DNA Calc 1,018 reviewed, 0 pending. CalcVBA stays at 53 reviewed, 0 pending. These include 329 and 9 merges with no independent edits respectively. Excel is unavailable here. Decisions needed: nothing.
