# Undoing the thirteenth pupil makes a full class register say “No rows”

**Medium · contradictory confirmation.** The clerk sees an empty list and a message confirming an entry that was just undone. All twelve earlier entries are safe. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [class12.xlsx](cases/class12.xlsx) in a fresh session. Use a window about 620 pixels wide. Switch from Grid to App. The list shows Rows 1–12 of 12.
2. In Add to Table1 enter ID `S13`, Tab, class `B`, Tab, Space to tick Present, Tab, Down to select Yes, Tab to Submit and Enter.
3. Choose **Next rows** below the list. Check [S13 on the second page](cases/pupil13a.png). Press Ctrl+Z once.
4. Press Ctrl+Y, then Ctrl+Z again. Click Previous rows. Check Grid, save a copy and reopen it.

**Observed.** Undo leaves [“Added to Table1 as row 13” and “No rows” together](cases/no13a.png). The status bar says the addition was undone. Redo restores S13. Undo again empties the page. [Previous rows](cases/prev13b.png) brings back all twelve pupils but still confirms the thirteenth. The [reopened register](cases/saved12.png) has S01 through S12, with seven present, five eligible and a cost of 225. The App then opens on the twelve records without the old receipt.

**Expected.** The only remaining page should show Rows 1–12 of 12. The confirmation for S13 should clear or reflect Undo. The App guide in `docs/design/front-end/MINI_APPS.md` describes adding a row as one Undo step. The data followed that rule, but the form and list gave conflicting accounts of it.

**Frequency.** 2/2 fresh opens through adding S13, Undo, Redo, Undo, Previous rows, Grid and Save As. Checked the second download in a fresh session. Also seen in dark mode after entering through S14 and undoing the last two pupils.
