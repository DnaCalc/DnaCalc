# Board says five orders have blank shipping details even after the last blank is filled

**Medium · misleading work list.** A dispatcher looking for orders still to arrange sees 354 of work in “(Blank)”. Only one order worth 26 needs a decision. The other four are on hold or cancelled. No entries are lost. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. Open [ship9.xlsx](cases/ship9.xlsx) in a fresh session. In Grid widen column E to read the labels. Check Ship in B2:B9 and select F3. [Only PO07 has no entry](cases/jobstarta.png). The sheet sums the costs with an empty Ship using `=SUMIF(Table1[Ship],"",Table1[Cost])`.
2. Switch to Board. Check Lanes is Ship, by month, and Total is Cost. In “(Blank)” select PO04 and press Enter. Read Ship, then close the panel.
3. Type `Cancelled` in Find cards. Inspect the remaining cards. Press Escape to clear the search.
4. In Grid type `Hold` in B8, press Enter and inspect F3:F5. Return to Board. Save As, open the download in a fresh session and compare the two views again.

**Observed.** “(Blank)” has five orders totalling 354. The [Row panel](cases/jobholda.png) shows Cancelled for PO04. [Searching for Cancelled](cases/cancela.png) finds both cancelled orders, worth 30, in “(Blank)”. After the last blank is filled and the book reopened, [Grid shows zero unplanned, 324 on hold and 30 cancelled](cases/allfull.png). [Board still says five blank, 354](cases/allfullb.png). The cards show just order and cost.

**Expected.** Blank should identify the one empty cell worth 26 at first and none after step 4. Grouping everything without a date together may be intentional. If so, the heading needs to say that and the cards need to distinguish explicit decisions from missing entries. The January and February figures of 180 and 90 are correct throughout.

**Frequency.** 2/2 fresh opens through the search, filling B8 and Save As. Checked both views after reopening the second download.
