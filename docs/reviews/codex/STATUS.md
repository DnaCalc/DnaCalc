# Independent review · 2027-01-02 02:32 UTC

**All 29 original examples since the review resumed have repairs. Two follow-ups still change saved formulas** on clean master `9433c0ba3`. Both depend on how a name is spelled. Using the spelling in its definition worked in both examples.

**[F9 can replace 11 with 47](selected-name.md#f9-reads-47-instead-of-the-local-11).** In `=LET(été,11,ÉTÉ)` the worksheet reads the local 11. Selecting `ÉTÉ` and pressing F9 inserts the workbook's 47. In 128 trials F9 made 56 wrong substitutions, including 21 errors.

**[Function Arguments can turn a reference into text](previewed-argument.md#the-dialog-quotes-strasse).** A preview showing `#NAME?` can put quotes around `STRASSE` even though the workbook knows `Straße`. After correcting the source, COUNT stays at 0 instead of 1. Five of 48 trials failed.

**All five latest repairs held on the original cases.** [Calculate Now](calculate-other-sheet.md) ran in all 172 modeled trials. All 517 [saved charts](shortened-chart-counts.md) and 90,720 [tab readings](two-site-tabs.md) agreed. F9 refused all 60 unsafe substitutions in the original set. All 390 original preview trials agreed with direct entry. Native Linux only. No live Excel or browser.

Master's [register](../findings.tsv) lists 179 reviewer reports: 176 repaired, two no-fault and one awaiting Excel. [Commit queue](STATE.md#review-queue): 1,425 reviewed, 510 pending.
