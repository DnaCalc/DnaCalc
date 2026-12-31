# Adding staff cost on Time charges for five arrivals instead of four hours

**High · wrong saved cost.** A queue model charges 600 for a shift that costs 480. The formula goes into another worksheet even though both Grid and Model map were on Time. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh session open [days151.xlsx](cases/days151.xlsx). Select Time!B2, the clock’s tick counter. Each tick represents one hour here. Desk!B2 holds the five jobs that arrive per hour. The Actual sheet has 144 daily changes, bringing the workbook to 151 formulas.
2. Switch to Model map. In the worksheet overview choose **Open** for Time. With the clock paused, press **Step** three times. Check that the path says Workbook › Time and the tick is 3.
3. In the box beside Add block type [`StaffCost = B2*120`](cases/ratestaff41a.png) and press Enter. Wait for the status message. Press Step once more.
4. Switch to Grid. Check [Time!B2](cases/tickstaff41a.png) and [Desk!B6](cases/deskstaff41a.png). Choose File → Save As.
5. Open [the download](cases/staff41b.xlsx) in a fresh session. Check Time!B2, then select Desk!B6 and press F9.

**Observed.** The status bar says [“The selection is not in this view”](cases/messagestaff41a.png). No StaffCost block appears on Time. Desk now has StaffCost in A6 and `=B2*120` in B6. The saved workbook has tick 4 and cost 600. On reopening the clock starts at zero, but [StaffCost still shows 600](cases/readstaff41b.png).

**Expected.** Adding a formula while looking at the Time worksheet should read B2 there. If that sheet cannot take a block, the command should say so before writing anywhere else. The path and the worksheet level described under “Workbooks of any size” in `docs/design/front-end/book/07-model-map.md` identify which sheet is open. Four hours at 120 cost 480. In a fresh control, entering `StaffCost = Time!B2*120` also put the formula on Desk, but [the amount was 480](cases/deskstaff41c.png). Opening Actual and adding `NetChange = SUM(D2:D145)` put the block on Actual and gave the correct −508.

**Frequency.** 2/2 fresh opens through saving and fresh reopening. In the first run I used Undo and Redo just after Enter. The status bar confirmed “Undid · Add StaffCost” and “Redid · Add StaffCost”. The second run went straight from Enter to the fourth step.
