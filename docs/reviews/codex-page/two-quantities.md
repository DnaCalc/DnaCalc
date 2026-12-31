# App silently drops the last quantity entered when two fields share a cell

**High · wrong quantity saved.** An App maker can show an input twice. A clerk who corrects the order from 3 to 9 in the other field can still invoice 3. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a fresh page open [twice.xlsx](cases/twice.xlsx). Switch from Grid to App. Units and Units on invoice both start at 4. Charge is 100.
2. In **Units on invoice** replace 4 with 3 and press Tab. Go back to **Units**, replace 4 with 9 and press Tab. Check [both entries](cases/conflict.png).
3. Click Apply inputs once. Read the fields and the charge. Switch to Grid and check B1 and B2.
4. Undo and Redo, then Save As and open the download in a new session. As a control, start again from the original and change just Units to 9.

**Observed.** The App accepts both different entries without flagging the conflict. [Both fields become 3](cases/conflict-end.png). The 9 entered last disappears. Grid has 3 and 75. Undo restores 4 and 100. Redo and reopening give 3 and 75. Changing only Units to 9 gives 9 in both fields and 225. Reversing the order of typing or moving Units on invoice above Units in the builder still gave 3 in the conflict test.

**Expected.** App builder says batched inputs “change the workbook together”. Here the two fields refer to the same B1 and the only charge formula is `=25*B1`. They cannot both be applied. Keep the two copies in sync or flag the conflict before changing B1. Otherwise the user cannot tell which of two charges, 75 or 225, will be posted.

**Frequency.** 2/2 fresh opens of the attached book through Apply, plus once when creating it. Checked Grid, history and the saved result on creation. Checked the single-field control and both order variations on the fresh opens.

**To make the book.** Put Units and 4 in A1:B1, Charge and `=25*B1` in A2:B2. Select B1, enter App builder and create a page. Use Add selected cell twice, labelling the fields Units and Units on invoice. Return to Grid, select B2, add it as Charge and switch input mode to batched.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** In 2/2 fresh opens, entering 3 in Units on invoice and then 9 in Units still produced 3 in both fields and a charge of 75. Saved both and reopened the second with B1 = 3 and B2 = 75.
