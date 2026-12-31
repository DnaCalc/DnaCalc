# When the last job changes crews, Red’s read-only Board starts editing Blue’s jobs

**High · wrong work list and risk of saving another crew’s changes.** The Board keeps its name while switching from a formula’s results to the editable master table. The change is visible in the List box, with no warning or request to choose a replacement. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [redteam.xlsx](cases/redteam.xlsx) in a fresh session. Select Board. The **Red crew** Board uses RedJobs, a Notebook formula that returns a header and the repairs assigned to Red. [Tap and Valve](cases/redstarta.png) are worth 280 and 125. The Board says the cards cannot be moved here.
2. In Grid type `Blue` in C5 and press Enter. Board now correctly shows [only Tap](cases/redtapb.png).
3. Return to Grid, type `Blue` in C2 and press Enter. Check [the Red count and value in G2:G3](cases/redzerob.png). Both are zero. Return to Board.
4. Use Undo once and Redo once. Click Tap and press Ctrl+Right. Check B2 in Grid. Use File → Save As and reopen the copy in a fresh session. Compare Grid, Board and Notebook.

**Observed.** The [Red crew Board now shows all four Blue jobs](cases/redsa.png). List changes to Table1, the read-only message vanishes and + Card appears. Undo returns to the one Red card and Redo switches back to four Blue cards. [Ctrl+Right moves Tap to Done](cases/wrongcrewa.png). In [the saved file](cases/bluejobb.xlsx), [B2 is Done](cases/bluegb.png) and Red crew still shows Blue jobs. [RedJobs in Notebook](cases/emptyreda.png) contains only the four column headings. The job status changed only when I moved the card.

**Expected.** A crew with no jobs should see zero cards or a message that its list has no data rows. The Board guide in `docs/design/front-end/BOARD.md` says a Board remembers the list chosen for it. Even if a header alone no longer qualifies as a list, switching to an editable table needs an explicit choice.

**Frequency.** 2/2 fresh opens through Undo, Redo, moving the card, saving and reopening. As a control after the second reopen, assigning Valve back to Red in C5 [restored RedJobs, the read-only warning and the 125 total](cases/crewback.png) without touching the List box.
