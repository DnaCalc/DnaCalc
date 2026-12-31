# Undo leaves Board showing fees of 275 and 180 as pupil counts

**Medium · misleading totals.** Someone counting seats for a school trip sees **Pupils** selected while both lanes show money. The headcounts in Grid are intact. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [owed27b.xlsx](cases/owed27b.xlsx) in a fresh session. [Grid](cases/busgrid27b.png) has five slips. All pupil counts are filled in. R05 has three pupils and a pending fee. F1 and F2 add the known fees by status.
2. Switch to Board. Lanes is Status. [Total shows None](cases/oweagain27b.png), although the headers show 275 Due and 180 Paid. Open Total and choose **Pupils**. Check that [Due has 7 pupils and Paid has 2](cases/seats27b.png).
3. Choose File → Save As. Click the Undo arrow once to undo the change of total. Read the Total menu and the same two lane headers together. Choose File → Save As again.
4. Open the [second download](cases/undoowed27b.xlsx) in a fresh session and check Grid and Board.

**Observed.** After Undo, [Total still says Pupils while Due says 275 and Paid says 180](cases/stillowe27b.png). These numbers are 150 + 125 and 100 + 80. Choosing Pupils again and [pressing F9](cases/f9owe27b.png) leave them in place. The saved Board setting in `customXml/item1.xml` has reverted to Fee. [Reopening shows None](cases/againundo27b.png) with the same two amounts. Neither worksheet data nor formulas changed.

**Expected.** The Board section in `docs/user/README.md` describes Total as adding a column per lane. Undo should restore the column name with its numbers. Fee should identify the amounts. Pupils must mean 2 + 2 + 3 = 7 and 1 + 1 = 2. Even the fully priced Paid lane is mislabeled. There are no failed calculations here, unlike [the partial cost after a formula error](board-partial.md).

**Frequency.** 2/2 fresh runs through both saves and fresh reopening of the second download. In both I first made the starting file by opening [busfees27.xlsx](cases/busfees27.xlsx), choosing Board with [Fee selected](cases/yesfee27a.png), double-clicking R05, clearing Fee with Ctrl+A and Backspace, pressing Tab and closing the panel. I returned to Grid, selected C6, saved and restarted. One run included Undo and Redo of the fee edit before saving. A third fresh open of the pending slips gave the same wrong counts without saving between the choice and Undo.

**Control and recovery.** Replacing R05's 200 with an explicit zero instead of clearing it gives the same fee totals and [Undo correctly shows Fee](cases/undoowe27c.png). For a pending amount, [Redo](cases/redoseats27b.png) restored the headcounts. Switching Total to None and then to Pupils also [restored them through reopening](cases/againowe27.png).
