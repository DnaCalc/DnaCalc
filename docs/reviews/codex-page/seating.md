# Moving a group to the late show erases its seating instructions

**High · lost data.** The desk loses the instructions for 12 prepaid seats, including a warning against reselling them. Moving the group straight down in Board clears a field the clerk never edited. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [reserve22.xlsx](cases/reserve22.xlsx). In Grid select G1. [B3 holds 256 characters](cases/beforegate22a.png) for T02. Only T03 lacks instructions, so G2 shows one missing entry and G3 shows four seats without instructions.
2. Switch to Board. Check Instructions in Lanes, Show in Across and Seats in Total. Find [T02 at upper right](cases/gateboard22a.png). It already appears in **(Blank)** with T03. The lane total is 16.
3. Drag T02 straight down from Early to Late in that same column. Release over the centre of T03. Return to Grid and check B3, C3 and G1:G3.
4. Choose File → Save As. Open [the download](cases/gatenote22b.xlsx) in a fresh session, select G1 and press F9.

**Observed.** [T02 moves to Late](cases/aftergate22a.png) and the lane total stays at 16. There is no warning. Grid now agrees with that total because the move cleared B3. [On reopening](cases/reopengate22b.png), C3 says Late, the length is zero and two groups have no instructions. The saved worksheet contains no B3 cell. F9 changes nothing.

**Expected.** Only Show should change. The Board guide in `docs/design/front-end/BOARD.md` describes each lane as a value of a column. T02 belongs in a lane for its existing instructions. A vertical move within that lane should keep them. Six seats stay in Early and 12 + 4 + 3 = 19 go to Late. Only T03's four seats should lack instructions.

**Control.** Open the original fresh, select B3 and press F2, End, Backspace, Enter to remove just the final period. At 255 characters, [T02 has its own lane](cases/gateboard22c.png). Drag it straight down into Late in that lane. [All 255 characters survive](cases/reopengate22c.png) in [the reopened control](cases/gatenote22c.xlsx).

**Frequency.** 2/2 fresh opens through the drag, save, fresh reopen, F9 and resave. In the first run [Undo restored the text and Early](cases/undogate22a.png) and Redo erased the text again before saving. Also seen while making the example. The 255-character control passed once.
