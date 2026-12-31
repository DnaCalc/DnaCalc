# File says nothing changed and closes over a Notebook formula the user asked to keep

**High · lost work.** Someone leaving an unfinished calculation for tomorrow loses the revised formula even after downloading a copy. The last run results remain correct. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh session open [spend.xlsx](cases/spend.xlsx) and switch from Grid to Notebook. The three cells are Budget = 750, Spent = 140+90 and Leftover = Budget − Spent.
2. Double-click the formula beside Spent, press Ctrl+A, type `=140+90+18+42` and press Escape to leave the text for later. Confirm that [the new text is visible](cases/spending.png) with “Edited · not run” and the previous result 230.
3. Click File and read the change status. Choose Save As. After the download finishes, choose File → Close.
4. Open the downloaded copy and switch to Notebook. Look for the edit and the option to run it.

**Observed.** [File says “No changes since it was opened or last saved”](cases/nochanges.png). Save As reports a download and the bottom bar still counts an unrun cell. Close takes the user straight to a blank book without warning that the text will be lost. [The reopened download](cases/unplanned.png), named planned.xlsx for the picture, contains only `=140+90`. There is no pending edit to run or revert.

**Expected.** The Notebook key guide says Escape will “Leave the cell, keep the text”. The old result should stay until the user runs the formula. The draft should survive saving, or the user should be told it will be lost and have a chance to keep it before the workbook closes. A new cell left with Escape already survives as “Not run yet”.

**Frequency.** 2/2 fresh opens through step 4. In two other downloads a new unrun cell `Travel = 3 * 110` survived, once in the very same file that lost the edit to Spent. Using Ctrl+Enter on the revised formula before saving also worked. Spent reopened at 290 and Leftover at 460.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens through Close and a fresh reopen of each download. File still reported no changes after Escape. The revised text disappeared from both copies. Spent still showed =140+90 and 230.
