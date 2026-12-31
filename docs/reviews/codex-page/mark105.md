# Board gives a new pupil a pass with 105 out of 100

**High · invalid mark saved despite a Stop rule.** Adding a card assigns a mark that moving an existing card into the same lane cannot assign. The mark feeds the pass calculation. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh session open [register.xlsx](cases/register.xlsx). The table has four pupils. C2:C5 allows whole numbers between 0 and 100, with a Stop alert. Select C2.
2. Switch to Board. Set Lanes to Mark. Click + Lane, type `105` and press Enter.
3. Drag S-03 from 45 into 105. Check the [refusal in the status bar](cases/markstop1.png). S-03 stays at 45.
4. In the empty 105 lane click + Card, type `S-05`, press Enter and then Escape. Check the [new card](cases/grade1.png). Click Undo then Redo. File → Save As.
5. Open [the download](cases/marks1.xlsx) in a fresh session. Select D6 and use Data → Data Validation → Circle Invalid Data. Try typing 106 into C6, press Enter, then Escape. Switch to Board.

**Observed.** Board adds S-05 with 105 and Pass Yes. Undo removes the row and Redo restores it. On reopening, [C6 is circled](cases/gradegrid1.png) and D6 still calculates Yes from `=IF(C6="","",IF(C6>=50,"Yes","No"))`. The saved Stop rule covers C2:C6 with the same limits. Grid refuses 106 there. [Board still shows the pass](cases/gradeagain1.png).

**Expected.** A mark from the lane heading should meet the same rule as a mark entered by moving a card. Refuse the invalid assignment before recording a pass. The rule did carry over to the new row, as covered by dc-7agsh. The failure here is accepting the initial value under that rule.

**Frequency.** 2/2 fresh opens through drag refusal, addition, Undo, Redo, fresh reopen, circle and direct edit refusal. Also seen on a fresh open skipping the drag.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4` · no longer reproduced.** The new card [left the lane empty](cases/nostudentb.png) and the status bar [reported the validation refusal](cases/nostatus11b.png). Three fresh opens, two with the attempted drag first and one without. In one run Undo removed the empty lane. After saving and reopening the other two copies the register still had four pupils and [C6 was empty](cases/regrade11b.png).
