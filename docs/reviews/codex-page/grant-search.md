# Replace All marks five grants Paid after the clerk checks one of two matches

**High · wrong saved payment register.** A school clerk checks a match before marking two grants Paid. Three applicants still under review disappear from the unpaid list. The register overstates payments by **2,325.75**. Chrome 143, prebuilt page `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. Open [stars39.xlsx](cases/stars39.xlsx) in a fresh session. On Awards, Grade is filtered to `A*`. S10 and S18 are under review. S12 is already paid.
2. Drag from B2 to B10. Press Alt+Q, type `Visible Cells Only` and press Enter. Check that the status bar counts three cells.
3. Press Ctrl+H. Enter `Review` in Find what and `Paid` in Replace with. Leave the options alone and click **Find All**. [The two results](cases/foundmark39a.png) are B2 and B10.
4. Click [the B10 result](cases/lookmark39b.png) in the list. With the same dialog open and still reporting two matches, click **Replace All**. Press Escape.
5. Choose File → Save As. Open [the download](cases/mark39b.xlsx) in a fresh session. Open the Grade filter, choose **Clear Filter From "Grade"** and check B5, B6, B8 and I7.

**Observed.** The dialog [reports five replacements](cases/donemark39b.png) while still listing only two matches. It gives no warning before widening the search. [After reopening](cases/showmark39b.png), all nine applicants are Paid. S13 at 625.75, S14 at 500 and S16 at 1,200 were outside the selection. I7 totals 10,047.50.

**Expected.** Change just B2 and B10. Payments should rise from 4,801 by 1,800 + 1,120.75 to **7,721.75**. The visible grade total of 5,520.75 is correct in both cases. The Find and Replace entries in `docs/user/classic-grid.md` describe searching the original selection and replacing the matches. Inspecting a listed match should keep that scope. If the scope changes, show the new matches before applying the replacement.

**Frequency.** 3/3 fresh opens through Save As. I chose B2 in two runs and B10 in one. I reopened one download for each result and cleared the filter. Both showed the three extra payments. In one B2 run Undo restored Review on the two visible grants and Redo marked them Paid again.

**Control.** In a fresh session, skip just the click on the result in step 4. Replace All [reports two changes](cases/donemark39c.png). After Save As and reopening, [S13, S14 and S16 are still under review](cases/showmark39c.png) and I7 is 7,721.75.

**Without a filter.** In two fresh sessions with [awards39.xlsx](cases/awards39.xlsx), drag from B2 to B4 and go straight to step 3. Find All lists just B2. Clicking it and choosing Replace All [changed five cells](cases/doneplain39a.png) in both saved files. This time S18 was also outside the selection. Only S10 should have changed, giving 6,601.

**Find Next.** In two further fresh opens of stars39.xlsx I pressed Find Next instead of clicking a result. B10 became active, both results remained listed and Replace All again saved five changes.
