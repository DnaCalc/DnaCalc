# A failed lookup inflates the Board’s blank status total from 55 to 1,255

**Medium · misleading work list.** A dispatcher checking which orders still need a scan gets one extra order worth 1,200. An existing scan failed its lookup. The worksheet values are intact. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [scangroup19.xlsx](cases/scangroup19.xlsx) in a fresh session. In Grid select D2. The Status formula returns empty text for an empty Scan, otherwise it looks up the scan in F2:G3. [B01 has scan R10 and an error in Status](cases/scanin19a.png). B02 has no scan.
2. Switch to Board. The saved lanes use Status and the total uses Amount. Open **Columns**. Compare the text under Status with the number beside (Blank). Click **(Blank) under Status**, leaving Scan alone.
3. Compare the filtered cards and their total with the worksheet checks in G5:G7. Double-click B01 to read its Status in the Row panel.
4. Change Scan from R10 to R11 and press Tab. Close the panel. Check the filtered list, Undo and Redo. Return to Grid and check G5:G7.

**Observed.** Under Status, [“1 blank” appears immediately above “(Blank) 2”](cases/cols19a.png). The [filtered list](cases/onlyblank19b.png) gives 1,255 with no warning. [The panel shows #N/A](cases/missing19a.png) for the 1,200 order. Changing the scan to a recognised code [leaves B02 at 55](cases/repairedscan19a.png). Undo brings B01 back into the blank list and Redo removes it.

**Expected.** The Board section in `docs/user/README.md` says selecting a value in Columns leaves only its rows. R10 is absent from the lookup list. That error needs investigation separately from the blank scan. In Grid, COUNTBLANK on Status returns one and SUMIF for empty Status gives 55 both before and after the correction. Only the error count changes, from one to zero. The Board should distinguish errors from blanks in its filters and totals.

**Frequency.** 2/2 fresh opens through the correction, Undo, Redo and saving [the corrected workbook](cases/match19b.xlsx). The corrected file reopened with B01 in Shipped and only B02 in (Blank). A third fresh open of the original with Order sorted Z to A also put B01 into the blank list. This uses ordinary text lanes. The [shipping case](blank-shipping.md) concerns grouping text decisions by month.
