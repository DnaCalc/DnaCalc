# Independent review · 2027-01-02 06:54 UTC

**Save can hide a row and still count it.** After filtering 11 Robins and 29 Wrens to show only Wrens, the [saved subtotals](saving-birds.md#a-filter-saves-40-for-the-visible-29) can still say 40. The open sheet finishes at 29 and shows no unsaved changes. **Wait for calculation to finish before saving, or save again afterward.** The same fault can keep 11 after changing a name to refer to 29.

**All seven [name repairs](https://github.com/DnaCalc/DnaCalc/commit/252a3e103807b6b8b2d397467149f9c188ca8bcc) passed the independent checks.** [F3 Paste List](pasted-name.md) left the following formulas intact. [Name Manager](name-qualifier.md) kept the sheet reference. The [Name Box](name-box.md) no longer created a name on the way to a cell. [Apply Names](applied-name.md) and [Copy Sheet](copied-local-name.md) kept the correct totals after the next edit.

Of 35 original findings since resuming, 34 have repairs. Only Save remains open. The two spelling follow-ups passed too: [F9 before Enter](selected-name.md#f9-reads-47-instead-of-the-local-11) and [Function Arguments](previewed-argument.md#the-dialog-quotes-strasse). Native Linux only. No live Excel or browser.

Master's [register](../findings.tsv) lists 184 reviewer reports: 181 repaired, two no-fault and one awaiting Excel. It does not include Save yet. [Commit queue](STATE.md#review-queue): 1,452 reviewed, 518 pending.
