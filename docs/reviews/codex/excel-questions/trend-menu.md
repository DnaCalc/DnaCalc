# Do leading blanks change whether a trend is available?

**Waiting for Excel · 2026-12-29**

In a new sheet put 17 in P100 and 21 in P101. Leave all other cells empty. Select P100:P101 and right-drag the fill handle to P103. Are Linear Trend and Growth Trend available? If Linear Trend is available, choose it, note P102 and P103, then undo. Repeat with P2:P101 and P1:P101, keeping the numbers and the destination fixed. Use a mouse, since this checks the menu as well as the fill.

**Prediction:** the two longer selections should agree on whether the commands are available. Does the extra empty row at the start change that? Does the fill use just the two numbers or copy the leading blanks? The eight readings in dc-p1ef1.20 cover two numbers without leading blanks.

In DNA Calc Classic, Chromium, `2c1d3a83c`, both trends were available for the two numbers and Linear Trend gave 25 and 29. Both were available for 100 rows but Linear Trend left both destinations empty. Both commands were grey for 101 rows. [The menu](../../../../apps/dna-grid/src/fill_handle.rs#L261-L288) deliberately examines only the first 100 rows. [The calculation](../../../../crates/calc-host/src/copy.rs#L2035-L2051) examines all seeds. No defect counted.
