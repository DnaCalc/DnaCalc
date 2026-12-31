# Board shows no work at any of three scheduled start times

**High · wrong shift totals.** The dispatch lead sees zero pallets due at 8:00, 9:30 and 22:00. Board puts all 67 in a fourth lane without a start time. Grid retains the correct schedule. Chrome 143, prebuilt page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. In a blank workbook paste at A1. Keep the automatic time formats. [Check Grid](cases/crewina.png). B2 shows 8:00 and the formula bar shows 8:00:00 AM.

   ```tsv
   Task	Start	Pallets
   Load	08:00	12
   Ship	09:30	30
   Collect	22:00	25
   ```
2. Select B2 and switch to Board. Choose Start for Lanes and Pallets for Total. Check each lane, then click Show each.
3. Use File → Save As and open the download in a fresh page. Switch to Board again. [palleta.xlsx](cases/palleta.xlsx) is the saved example.
4. As a comparison, in Grid replace just B2:B4 with 06:00, 12:00 and 18:00. Return to Board. Undo and Redo the paste.

**Observed.** [All three time lanes](cases/crewba.png) have zero cards and zero pallets. “1 more values” contains the three cards and 67 pallets. Show each leaves them together. Reopening gives the same result. The [comparison times](cases/palletpass.png) work. Undo brings the wrong grouping back and Redo puts the jobs under the comparison times again.

**Expected.** One job per time, with 12, 30 and 25 pallets respectively. The Board guide (`docs/design/front-end/BOARD.md`, “Large lists”) describes a combined lane for values beyond the twelve largest. There are only three start times, with no dates, month grouping or filters.

**Frequency.** 2/2 fresh blank books through Show each. Checked reopening on the first and the comparison with history on the second. Also observed on a Ctrl+T table with end times and charges. Typing the three times individually gave the same result at 150% worksheet zoom. In a [686-pixel window](cases/emptylanes.png) the three empty lanes filled the screen. All the jobs were off to the right. At 125% the counts were still zero.

**Mixed schedule.** With [8:00, noon and 22:00](cases/palletmix.png), noon alone shows the right load. Select Ship and press Ctrl+Left. [Grid changes Ship to 8:00](cases/shiftback.png), but the 8:00 lane still shows zero instead of 12 + 30 = 42. Undo restores noon in Grid.

**Recheck on `8404e287515833b4d410d62b2ec9939b819c10b4`.** 2/2 fresh opens of palleta.xlsx. All three time headings still showed zero and the extra lane listed Load, Ship and Collect with 67 pallets.
