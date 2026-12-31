# Pressing N on a pending visit opens a billable visit in another zone

**High · wrong status, route and fee saved.** A dispatcher adding a return call from a Pending card can put it straight into Billed and add 425 to the invoice total. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [visits31.xlsx](cases/visits31.xlsx) in a fresh session. On Repairs select D27. Job14 is Pending in Zone14. The 12 billed visits cost 5,100 in total.
2. Switch to Board. Leave Status in Lanes, Zone in Across and Fee in Total. Scroll to the bottom. Under **2 more values**, [click Job14 in Pending](cases/pendingvisit31b.png).
3. Press **N**. Type `Repeat14`, press Enter once and wait for the new card. Press Escape to close the next entry box.
4. Switch to Grid and check A28:D28 and G1:G6. Choose File → Save As, open [the download](cases/job31b.xlsx) in a fresh session and select D28.

**Observed.** N scrolls to the top and [opens the input under Billed in Zone01](cases/addingvisit31b.png). The change of column is visible before Enter. The Board then [counts 13 billed calls](cases/addedvisit31b.png). [On reopening](cases/backvisit31b.png), Repeat14 is Billed in Zone01, and its fee formula correctly charges 425 for that status. Fees reach 5,525. The Pending list still has 14 calls.

**Expected.** The Keys section of `docs/design/front-end/BOARD.md` says N adds a card in the same lane. Even when several zones share a row, Job14 belongs unambiguously to Pending. Keep Pending, and use the selected card’s zone or ask for one. With 15 pending calls and 12 billed, fees remain 12 × 425 = 5,100.

**Frequency.** 2/2 fresh opens through saving, fresh reopening and resaving. In the first run Undo in Grid removed the visit and restored 5,100. Redo restored 5,525. Both runs produced the same workbook contents.

**Control.** In another fresh session I assigned C13, C25 and C26 to Zone11 before step 2. This leaves twelve distinct zones. Job14 in Zone14 now has its own row on Board. The same N and Enter [saved Repeat14 as Pending in Zone14](cases/backvisit31c.png) with a zero fee. Searching for Job14 alone in the original workbook still grouped the zone and gave the wrong charge in one further fresh open.

**Recovery.** I reopened job31b.xlsx, went to Board, clicked Repeat14 and pressed Ctrl+Right to move it to Pending. Enter opened the Row panel. I changed Zone to Zone14 and pressed Tab. After closing the panel, saving and reopening, Repeat14 was Pending in Zone14 and total fees were 5,100.
