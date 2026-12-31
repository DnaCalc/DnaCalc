# After checking a sales formula, the saved sheet opens on blank columns

**Medium · confusing navigation.** A clerk checks the adjustment at the end of a total and cancels the edit. The next person opening the file sees an empty grid. All 39 weeks are still there. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [less27.xlsx](cases/less27.xlsx). Make Chrome 790 pixels wide at 100% zoom. Select [F1, gross sales](cases/open27d.png). It adds B2 through B40 as separate amounts and subtracts 125. F1:F3 show 19,765 gross, 15,300 cash and 4,465 due.
2. Press F2. Press Left Arrow once to see [the final deduction](cases/end27d.png). Press Escape. Do not type or scroll.
3. Choose File → Save As. In a fresh session open [the download](cases/exit27e.xlsx) and look at the first visible column and the cell address. Press Ctrl+Home.
4. For comparison, reopen the original fresh. Repeat with F2 followed immediately by Escape, skipping Left Arrow. Save and reopen.

**Observed.** After Left Arrow, Grid shifts right to show the end of the formula. [After Escape](cases/exit27d.png) the address says F1 but the grid starts at K. [On reopening](cases/again27e.png) the address says A1 and the formula bar says Week. Every visible cell is empty. The download has `topLeftCell="K1"` and `activeCell="A1"` in `xl/worksheets/sheet1.xml`. The cells, formulas and formats are unchanged. [Ctrl+Home reveals the ledger](cases/home27d.png).

**Expected.** Canceling an edit should bring the selected cell back into view. Moving the caret inside a formula should leave the next reader able to see the data. [Without Left Arrow](cases/again27f.png) the download opens on column A and the figures are visible.

**Frequency.** 2/2 fresh opens through Save As and fresh reopening. The control passed once. Also 2/2 at 850 pixels wide with plain delivery instructions in [loads27.xlsx](cases/loads27.xlsx). Use D3 in place of F1. [The saved dispatch list](cases/exit27b.xlsx) [opens on J with the tail of a note](cases/again27b.png), without the load numbers or the counts of 215 open and 68 sent. Skipping Left Arrow kept the list visible in a fresh control.
