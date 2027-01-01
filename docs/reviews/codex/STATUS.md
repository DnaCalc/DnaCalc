# Independent review · 2027-01-01 09:48 UTC

**All 12 repeated worksheet cases passed on master 95af0946d.** The copied count now gives 129, the addition after a spill exchange gives 148 and the filter keeps Monday out. The separate hidden Total Row check also passed. Together these independently confirm ten of the repairs in [the register](../findings.tsv).

**No new wrong result in the first round back.** Both slicers followed the right columns in 96 accepted edits. After reopening, DNA Calc refused all 32 attempts to insert or delete whole worksheet columns with slicers present. Editing table columns still worked. In 96 other trials a second table or range and its chart followed the Total Row above it. Tested through Classic's workbook commands and saved XLSX files, without live Excel or a browser.

Master lists 148 reviewer reports: 146 repaired, one no-fault and one awaiting Excel. These replace the December status figures and include follow-ups and questions.

[Commit queue](STATE.md#review-queue): 1,240 reviewed, 469 pending. The half-hourly review has resumed. Next: Reapply after changing a sort key.
