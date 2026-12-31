# Board shows a partial cost as the total when a calculation fails

**High · misleading total.** A person budgeting from lane totals can miss an entire expense. The error is visible on its card if the card and field are in view. The workbook formulas are intact. Chrome 143, page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start a blank workbook. Paste the following at A1 and enter `=SUM(D2:D3)` in F2 as an independent check on the two Open jobs.

   ```tsv
   Job	Status	People	Share
   Venue	Open	5	=1000/C2
   Lunch	Open	4	=600/C3
   Bus	Done	3	=210/C4
   ```
2. Select C2, switch to Board and choose Share under Total. [Open totals 350](cases/sharein.png).
3. Click Lunch, press Enter and change People from 4 to 0. Press Tab, wait for the result and click Close panel.
4. Compare the Open header with F2 in Grid. Try Undo and Redo. With People at 0, use File → Save As, open the download in a new session and return to Board.

**Observed.** [Open counts two jobs and shows 200](cases/shareout.png). The error in Lunch contributes zero with no indication beside 200 that it covers only Venue. Total now says None and no longer offers Share, yet both lanes still show sums. Done still shows 70. [Grid shows #DIV/0! in D3 and F2](cases/sharegrid.png). Undo gives 350 again and Redo repeats the discrepancy. The reopened Board still gives 200 and 70 with None selected.

**Expected.** The guide (`docs/user/README.md`, “The Board”) says Total adds up a column for each lane. The original amount is 1000 ÷ 5 + 600 ÷ 4 = 350. After the change the second share is undefined. The Open total should show the failure or clearly identify the 200 as incomplete. A reader should also be able to tell which field is being summed.

**Frequency.** 2/2 fresh blank workbooks through the comparison and history checks, once with history in Board and once in Grid. Saved and reopened the first.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** In 2/2 fresh books after setting People to 0, the Lunch card showed #DIV/0! and Open still showed 200. Grid F2 showed #DIV/0!. Undo and Redo restored and removed the Lunch share.
