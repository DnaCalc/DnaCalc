# One unpriced Open claim takes away cost totals even for fully priced Paid claims

**Medium · dead end in Board.** A clerk checking both the units and the money paid can see 21 units but cannot get back to the 1,100 total without changing the records or undoing the switch. The worksheet amounts are correct. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [costs30.xlsx](cases/costs30.xlsx) in a fresh session. Switch to Board. [Total shows Cost](cases/costclaims30b.png). The headings show 510 Due, 1,100 Paid and 225 Open.
2. Under Open click **+ Card**, type `R06`, press Enter, wait for the card and press Escape. Look at the toolbar between Across and Find cards.
3. Double-click R06 or select it and press Enter. Enter `5` in Units and press Tab. Leave Cost empty while awaiting a quote. Close the panel. Choose File → Save As and reopen [the download](cases/nocost30b.xlsx) in a fresh session.
4. Check [C7 and G1:G5](cases/newprice30b.png), then return to Board. Check Total and the headers. Open Total and select Units. Save As and reopen [the second download](cases/unit30b.xlsx) afresh.
5. In Board choose **Columns** and click Paid under Status. Open Total and try to select Cost again.

**Observed.** Adding R06 [removes the entire Total control](cases/missingtotal30b.png). The three cost totals remain. After entering Units and reopening, [Total says None](cases/backcost30b.png) while those same sums are still displayed. The only choices are None and Units. Selecting Units gives [11, 21 and 7](cases/switch30b.png). Even with [only the two paid claims visible](cases/onlypaid30.png), Cost is missing from the choices.

**Expected.** The Board section of `docs/user/README.md` says Total adds a column for each lane and that the workbook keeps the choice. The clerk should be able to switch between 12 + 9 = 21 units and 675 + 425 = 1,100 paid. Both costs are present. The pending quote is in another lane. If Board keeps showing cost totals while a quote is missing, Total should identify them as Cost.

**Frequency and control.** 2/2 fresh starts through both saves, fresh reopens and the Paid filter. In the first run Undo after adding R06 brought Total back and Redo hid it again. In a separate fresh open after step 4 I filtered to Paid, checked Cost was unavailable, entered `0` in Grid C7 and returned to Board. [Cost was selectable and Paid gave 1,100](cases/allowed30.png). Zero changes the missing-price count from one to zero, so it would be a false entry for a quote still outstanding.
