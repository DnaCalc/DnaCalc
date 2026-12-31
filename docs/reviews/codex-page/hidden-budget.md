# After Undo in Grid, a budget edit goes to a hidden Notebook sheet

**High · wrong sheet changed and saved.** A user returning to Sheet1 can overwrite a Notebook value while believing they are editing the only worksheet shown. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a blank workbook switch from Grid to Notebook. In the open formula field enter `Budget = 40` and press Ctrl+Enter. Leave “Show the worksheet Notebook” unchecked.
2. Switch to Grid. Enter `Budget` in A2 and `40` in B2 of Sheet1. I pasted the two fields together, separated by a tab. These are separate inputs with the same starting amount.
3. Switch to Notebook. Double-click the 40, Ctrl+A, type `60`, then Ctrl+Enter. Return to Grid and click B2. [Sheet1 is selected](cases/preundo.png).
4. Click the top Undo arrow once. The status says “Undid · Entered B2.” [Only Sheet1 is visible](cases/postundo.png), and the same budget row is on screen.
5. Click the 40 in B2, type `75` and press Enter. [Grid shows 75](cases/editbudget.png). Click the Sheet1 tab and check B2. Switch to Notebook to check Budget. Save As and reopen.

**Observed.** Undo restored Notebook's 40 but also put Grid on the hidden sheet. The underline disappeared from Sheet1 and the name box changed from B2 to Budget. No tab identified the active sheet. Clicking Sheet1 after the edit brings back 40. In the [saved workbook](cases/budget.xlsx), Sheet1 B2 is 40 and Notebook Budget is 75.

**Expected.** Undo should restore the Notebook value to 40 while Grid stays on a visible sheet. In that case step 5 would save 75 on Sheet1 and leave Notebook at 40. The Notebook's own switch and `docs/design/front-end/SKIN_ARCHITECTURE.md` §7.3 describe the backing sheet as hidden until the user chooses to show it.

**Frequency.** 2/2 fresh books. Checked the saved result on a fresh open of the second. Also saw the hidden sheet appear when undoing an edit to a spilled Notebook formula.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** Still present in 2/2 fresh starts through Save As. Both times choosing Sheet1 after entering 75 revealed 40. The second download reopened with Sheet1 B2 still at 40 and [the Notebook at 75](cases/buck75.png).

**Undo recheck on `b0bf095da98eb7e12151ec911259a33ff1259d26`.** In 2/2 fresh blank workbooks I confirmed that Sheet1 B2 stayed at 40 and the hidden sheet received 75. I reopened [the second download](cases/safe39b.xlsx) and checked [Budget at 75](cases/budgetopen39.png). Saving again preserved both numbers.

## Restore also opens the hidden sheet for editing

**High · lost formula and wrong saved deposit.** On `8404e287515833b4d410d62b2ec9939b819c10b4`, recovering one unfinished edit can put the next entry on the hidden sheet. No Undo is needed.

1. In a fresh session open [deskfloat22.xlsx](cases/deskfloat22.xlsx). Select Sheet1 B2. [The cash desk has an advance of 2,250 and a cost of 250](cases/float22x.png). In Notebook a separate advance of 16 × 150 comes from prepaid tickets.
2. In Notebook click the Walkup formula, press Enter, Ctrl+A, type `=9*125` and press Escape. Leave [Walkup edited but unrun](cases/pending22x.png). Wait two seconds, reload the page and choose Restore for the one held draft.
3. Let Grid settle. Leave the sheet tabs alone. Click B2 beside Advance, type `2100` and press Enter. Check the totals, then click the Sheet1 tab and look at B2 again.
4. Switch to Notebook. Choose File → Save As. Open [the copy](cases/postfloat22y.xlsx) in a fresh session. Check Sheet1 and Notebook.

**Observed.** [Sheet1 is the only tab but has no underline](cases/restz22.png). The name box says Walkup and the grid shows the Notebook's figures. B2 contains `=16*150`. Typing 2,100 [replaces that formula](cases/changefloat22x.png) and cuts Deposit from 2,875 to 2,575. [Sheet1 still has 2,250](cases/realfloat22x.png). [The reopened Notebook](cases/openfloat22y.png) has the constant 2,100. In the downloaded worksheets the only changes are to the hidden sheet.

**Expected.** Restoring the Walkup draft should leave Grid on a visible sheet or return to Notebook with the draft. The cash desk adjustment should leave 2,100 − 250 = 1,850 in the float. Until Walkup runs, the deposit should remain 16 × 150 + 5 × 125 − 150 = 2,875.

**Frequency.** 2/2 fresh starts through the edit, Save As and fresh reopening. In a third fresh session I went back to Grid before reloading. Restore still opened the hidden sheet, as pictured above. This time I clicked Sheet1 before editing B2. [Float came to 1,850](cases/fixfloat22.png) and [the Notebook formula survived](cases/proper22.png).

**Even with all edits run.** In two further fresh opens repeat step 1, then edit Advance in Notebook to `=15*150` and press Ctrl+Enter. [Deposit now shows 2,725](cases/pending22comm.png). Switch to Grid, wait two seconds, reload and restore one committed change with zero drafts. [Advance in B2 is now 2,250 on both sheets](cases/committed22.png), making it especially easy to miss which one is open. Repeat steps 3 and 4. Both runs left Sheet1 at 2,250 and [cut the deposit to 2,575](cases/openfloat22commit.png) in [the saved workbook](cases/postfloat22commit.xlsx). The deposit should stay at 15 × 150 + 625 − 150 = 2,725.
