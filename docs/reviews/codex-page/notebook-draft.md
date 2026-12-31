# “Previous result” covers the proposed budget before the user runs it

**Medium · confusing amounts.** The user cannot reliably compare the proposed amount with the current one before choosing Run or Revert. Chrome 143, prebuilt page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a blank book switch to Notebook. Type `Budget = 125000` in the first field and press Ctrl+Enter.
2. Press Enter to edit the value. Press Ctrl+A and type `152000`.
3. Press Escape to leave the cell with the draft pending. Look at the amount beside Budget before running or reverting it.

**Observed.** “Previous result” is printed on top of the proposed 152000. The old 125000 also overlaps “Edited · not run”. Compare the [normal window](cases/esc.png) with the [narrow window](cases/escsmall.png). The two numbers are present in the page text, so a text-only check misses the problem.

**Expected.** The Notebook key guide says Escape leaves the cell and keeps the text. Both numbers and their labels should be readable separately, especially when only two digits have swapped places.

**Frequency.** 2/2 fresh books at 1250 CSS pixels wide and again in both at 644 pixels. Run all edited cells applied 152000 and Undo returned 125000 in the first test. Revert cell kept 125000 in the second. No data loss observed.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh starts at 1250 and 644 pixels. In both widths “Previous result” still covered 152000 and the previous value overlapped the edit label.
