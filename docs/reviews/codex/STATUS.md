# Independent review · 2027-01-01 18:01 UTC

**Fourteen worksheet faults still reproduce on clean master `e29244f4d`.** Of 22 confirmed since resuming, eight are repaired. Windows Excel also split the [comma-separated custom list](saved-site-order.md), so that case no longer counts. The separate [site code](saved-site-code.md) still changes order after reopening.

**Two commands can lose data.** [Shifting cells or creating a table](shifted-bird-count.md) erased a typed 29 below a shortened formula. [Remove Duplicates](duplicate-bird-counts.md) removed a site but kept its 38 birds, saving 67 instead of 29. Using Paste Values in a separate range first worked in all 16 trials.

**Other commands miss cells filled by formulas.** [Current Array](current-array-counts.md), [Current Region and filtering](region-counts.md), [Ctrl-drag](fill-spilled-count.md), [Insert Chart](chart-spilled-counts.md) and [saving a chart](saved-chart-counts.md) can all leave out counts. The [time](shortcut-time.md) and [date](shortcut-date.md) shortcuts can put the wrong type in a cell.

Four calculation cases remain: [what-if tables](linked-trial.md), [Total Row averages and Count](matching-averages.md), [error text length](switched-error-length.md) and [a moved OFFSET sum](cut-named-offset.md). Tested workbook commands and files on Linux, without a browser or live Excel.

Master's [register](../findings.tsv) lists 158 reviewer reports, separate from the 14 open cases: 155 repaired, two no-fault and one awaiting Excel. [Commit queue](STATE.md#review-queue): 1,355 reviewed, 500 pending.
