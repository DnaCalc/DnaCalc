# Next takes a payroll clerk outside “Only Team: Store” to a paid Port shift

**Medium · confusing navigation with a risk of changing pay.** The cards respect the filter. The Row panel steps outside it. I am unsure whether Next is deliberately meant to traverse the entire table. The panel identifies the worker and says “Row 2 of 6”, but it gives no warning that the worker is outside the active filter. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [wages10.xlsx](cases/wages10.xlsx) in a fresh session. Switch to Board and choose Columns → Store under Team. Check “Only Team: Store”, four of six rows. The two Due cards are W04 and W06.
2. To raise both rates from 80 to 88, click W04, press Enter and change Rate to `88`. Press Tab. Wait for W04 to show 704.
3. Click Next. Check the worker and team in the panel. For this test enter `88` in Rate again, press Tab and wait. Close the panel.
4. Switch to Grid. Inspect G3:G4 and I3:I4. Undo once, Redo once, Save As and reopen the copy.

**Observed.** [Next opens W05, a Port shift already marked Paid](cases/panel05a.png). The Store filter is still on and no W05 card is visible. The second edit changes Port’s pay for 7.5 hours from 750 to 660. The filtered cards and their totals give no sign of this change. Undo restores 750 and Redo brings back 660. The [download](cases/workerb.xlsx) [reopens with W05 at 88 and W06 still at 80](cases/ratebackb.png). Next alone changes no amount.

**Expected.** The user guide in `docs/user/README.md`, “The Board”, says clicking a value under Columns leaves only its rows. I would expect Next to open W06, the next visible worker. If it is intended to follow every worksheet row, the panel should make clear when an edit would affect a worker outside the filter.

**Frequency.** 2/2 fresh opens through saving and reopening. In a fresh control I closed the panel after W04, selected W04, pressed Down then Enter and entered 88. That reached W06 and [kept the Port shift at 750](cases/ratebackctrl.png). W06 earned 8 × 88 plus 2 × 132 = 968 for ten hours with overtime.
