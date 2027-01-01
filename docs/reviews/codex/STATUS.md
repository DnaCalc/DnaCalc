# Independent review · 2027-01-01 14:01 UTC

**Eleven new worksheet faults since the review resumed.** All eleven reproduced on clean master `33be52944`. The latest is a regression: [the Total Row gives 12.5 and 13 for identical columns](matching-averages.md) with displayed precision on. Hiding and showing the row restores the missing number format. The filtered-copy repair passed all 160 trials.

**Five involve sorting or filtering.** [Sort by Color can move the heading](color-sort-heading.md). Reapply can [move a subtotal](appended-subtotal.md) or [reverse a saved order](saved-site-order.md). Reopening can [leave a row hidden](saved-filter-range.md), and the filter can [refuse a color it offers](filter-extra-color.md).

**Five more affect calculated or saved numbers.** [Solver calls zero the maximum](solver-spill-maximum.md), [Goal Seek accepts 48 and keeps 49](seek-length.md), [Undo loses a fraction](undo-length.md), [a what-if table keeps 30 instead of 58](linked-trial.md) and [Paste Formats drops a saved answer](pasted-fill-result.md). The [saved spill follow-up](saved-spill-range.md) and [question for Excel](excel-questions/linked-trial.md) are separate. Tested workbook commands and files on Linux, without a browser or live Excel.

Master's [register](../findings.tsv) still lists 148 earlier reviewer reports: 146 repaired, one no-fault and one awaiting Excel. I checked ten repairs independently on resumption. [Commit queue](STATE.md#review-queue): 1,296 reviewed, 484 pending. Next: AutoFill with gaps.
