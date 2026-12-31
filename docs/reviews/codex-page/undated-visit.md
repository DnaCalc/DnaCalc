# A job added under December on the Board disappears from December’s schedule

**Medium · misleading entry and incomplete schedule.** A crew gets the job, but the month loses the visit and its 350 fee. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [crewmonth12.xlsx](cases/crewmonth12.xlsx). Each visit costs 350. December and January each have two visits and 700 in fees.
2. Select B2 and switch to Board. Leave **Lanes** at Crew and **Across** at Due, by month. In the Red column under **Dec 2026**, click **+ Card** immediately below Cable. Type `Seal` and [check the entry is under December](cases/seal12a.png). Press Enter, then Escape.
3. Return to Grid. Check C6 and the summary at E1:G4. Click Undo and Redo. Save As and open [the download](cases/undated12b.xlsx) in a fresh session. Inspect C6 and Board again.
4. On Board switch **Lanes** to Due, by month. Double-click Seal in (Blank), type `12/22/2026` in Due and press Enter. Check December again in Grid.

**Observed.** Red gets a third job, but [Seal appears at the bottom in (Blank)](cases/blankseal12a.png). The Board never asks for a day or warns that the job will be undated. Undo removes it. Redo and [reopening leave C6 empty](cases/sealg12b.png), December at 700 and Undated at 350.

**Expected.** A control inside December should schedule the job there or explain that it needs a date before accepting the job. A month alone cannot specify a particular day. With the same dates used for [Lanes instead of Across](cases/bydate12a.png), Board already explains how to change the date and offers no **+ Card** inside a month. Entering the date in step 4 [gives three visits and 1,050 for December](cases/newdate12.png). The worksheet counts are correct for the dates actually saved.

**Frequency.** 2/2 fresh opens through Undo, Redo, reopening and correction. Also seen while adding an invoice under December in a different file. With a text team name as Across in a separate job list, **+ Card** filled both the status and team correctly.
