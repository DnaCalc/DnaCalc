# A job booked on Blue’s filtered Board adds 350 to invoices but reaches neither crew

**High · invalid booking saved.** A dispatcher can bill a visit that neither team sees on its work list. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [visits14.xlsx](cases/visits14.xlsx) in a fresh session. Blue and Red have one booked job each at 350. Crew has a Blue,Red list with a Stop alert and Ignore blank off.
2. Select B2 and switch to Board. Leave Lanes at Status, Across at None and Total at Fee. Choose **Columns** and click **Blue** under Crew. Check that “Only Crew: Blue” and “2 of 4 rows” appear.
3. Under Tap in Booked, click **+ Card**, type [Pipe](cases/blueentry14a.png), press Enter once, wait for the box to clear and press Escape.
4. Switch to Grid and select D6. Choose Data → Data Validation → Circle Invalid Data. Save As and open [the download](cases/unowned14b.xlsx) in a fresh session. Repeat Circle Invalid Data. Check Board both unfiltered and with Blue selected again.
5. In Grid enter `Blue` in C6. Return to the filtered Board. Undo and Redo the correction, save and reopen.

**Observed.** [The count changes to 2 of 5](cases/bluevisible14b.png). Pipe disappears and Blue’s booked total stays at 350. There is no warning or request for a crew. [The reopened sheet circles C6 as invalid](cases/circle14b.png). Its validation list now covers C2:C6. D6 calculates 350 from `=IF(B6="Booked",350,0)`. The [unfiltered Board](cases/unfilter14a.png) shows three bookings at 1,050, but Blue and Red still account for only 350 each. Entering Blue [puts Pipe on the list](cases/fixedblue14.png) and brings Blue to 700. Undo hides the job again. Redo and reopening keep the correction.

**Expected.** Board should collect a valid crew or flag the incomplete booking where the dispatcher can finish it. I’m unsure whether a filter alone should automatically assign Blue. The problem is accepting a billable row that fails the workbook’s own check and immediately hiding it. The Board section of `docs/user/README.md` describes the column filter and adding a row from a lane. In a fresh control, setting **Across** to Crew before filtering and using **+ Card** under Blue’s Tap [kept Pipe visible and assigned Blue](cases/bluevisible14across.png). The fee total then reconciled at 700 + 350 = 1,050.

**Frequency.** 2/2 fresh opens through saving, reopening and checking the invalid cell. Checked the correction and history on the second. Also seen on a separate repairs list with a required Owner.
