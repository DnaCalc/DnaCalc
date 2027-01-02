# Can Kir and Kır be separate worksheets?

**Waiting for Excel for Windows · 2027-01-02.** [DNA Calc accepts both, then rewrites a reference](../two-site-tabs.md). Please record the Excel build and the Windows and Excel languages. Use a new local workbook in each direction.

1. Put 11 in `Sheet1!A1` and 29 in `Kir!A1`, with Sheet1 first. In Sheet1 enter `=A1+Kir!A1`, `=SHEET("Kir")` and `=INDIRECT("'Kir'!A1")`. Record their results.
2. Rename Sheet1 to `Kır` (middle letter U+0131, dotless). Does Excel accept the name beside `Kir` (middle letter U+0069)? If it refuses, record the message, names and formulas and stop that trial.
3. If accepted, record the tab names, formula texts and results. Type `Sheet1` as the first tab's name again without Undo. Save, reopen and recalculate. Does the first formula still name `Kir`?
4. Swap the spellings `Kir` and `Kır` throughout the steps and repeat. Try `Kïr` (middle letter U+00EF) beside `Kir` as a control.
