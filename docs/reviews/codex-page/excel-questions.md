With D1 limited to whole numbers 1–10 by a Stop rule and D2 set to `=D1^2`, does Excel Goal Seek allow D2 to reach 144 by changing D1?
DNA Calc bcae41754 reported success twice, once from 5 and once from 8 on reopen. It stored just over 12, which Circle Invalid Data flagged.

If a scenario stores B1 = 22 and B2 = 43, and B2 is later changed to `=2*B1`, does Excel warn before Show replaces the formula?
In two fresh opens on bcae41754, What-if → Rush → Enter in cells replaced the formula with 43 without warning. Undo restored it.

In [traina.xlsx](cases/traina.xlsx), does Excel’s ordinary Ctrl+C on A1:C4 with Status filtered to Due include the filtered-out Flight when pasted on a new sheet?
DNA Calc `8404e2875` included Flight and its paid 925 in both the clipboard text and the new sheet in 2/2 fresh opens. Visible Cells Only before copying excluded it.

In [rate15a.xlsx](cases/rate15a.xlsx), after typing `=B2*90` to fill Pay and pasting `=B2*90+50` and `=B3*90+50` over both formulas, does Excel apply the 50 allowance when a third row is added?
On `8404e2875`, entering Third in A4 and 8 in B4 gave 720 in 2/2 fresh builds of the table. Typing the new formula in C2 to fill the column instead gave 770.

In a table with marks 80, 27, 56 and fixed fees 0, 125.75, 0, replace C2 with `=IF(B2<50,125.75,0)` and press Ctrl+D on C2:C4. [Starting point after Fill Down](cases/retake18a.xlsx). When P4 is typed in A5 and 45 in B5, does Excel extend the fee formula to C5?
DNA Calc `8404e2875` left C5 empty and total fees at 125.75 in 2/2 fresh builds. Clearing C2:C4 first and letting the table fill the formula from C2 gave 251.50 after P4.

In [coach28.xlsx](cases/coach28.xlsx), after sorting Item A to Z, does Excel's Coach scenario follow Transport to B4, stay at B2, or prevent the sort? Does Show warn before replacing the catering formula?
DNA Calc `8404e2875` kept B2 through saving and reopening. Enter in cells replaced the formula with 1,450 without warning in 2/2 fresh starts.

In [filtered29.xlsx](cases/filtered29.xlsx), append East, 1050, 750 as the next table row with Outlet still filtered to Lake, Pier and West. Does Excel show East in the list and chart until Data → Reapply?
On `8404e2875` after adding East through App, Grid and the saved chart included East despite its unchecked filter box in 2/2 fresh opens. Reapply removed it from both.

With [deliver33.xlsx](cases/deliver33.xlsx) filtered to East only, does Excel print the note on filtered-out D3 when printing the active sheet with notes at the end?
On `8404e2875` the PDF shows East on page 1 and both East and North notes on page 2 in 3/3 fresh opens. Print Selection on A1:D2 included just D2’s note.

In [deskonly37.xlsx](cases/deskonly37.xlsx), with Crew filtered to Desk, does Excel's status bar include Dock when dragging from I2 to I7 over the three visible Pay amounts?
On `b0bf095da` DNA Calc gave Count 6 and Sum 3,350.39 in 2/2 fresh opens. Visible Cells Only gave Count 3 and Sum 1,582.51, agreeing with the visible subtotal in L9.

In [moved41.xlsx](cases/moved41.xlsx) set calculation to Manual, change C3 on Late shift to 275.25, then at Close!A8 consolidate B1:E5 and H1:K5 of Late shift with Sum, Top row and Left column. Does Excel use the old Net for Patio or recalculate before writing the totals?
DNA Calc `b0bf095da` gave 2,180.75 sales, 231.25 refunds and 2,949.50 net in 2/2 fresh opens. F9 afterwards left the net 1,000 too high. F9 before Consolidate gave 1,949.50.

In [above41.xlsx](cases/above41.xlsx), click A1 on Deposit log and choose Data → Subtotal → Remove All. Does Excel remove the 11 page breaks created by Page break between groups along with the subtotals?
DNA Calc `b0bf095da` preserved all 11 in 2/2 fresh opens. Print Selection on the restored A1:F25 showed 12 pages at 100%, compared with one page at 100% before grouping.

In [space41.xlsx](cases/space41.xlsx) cut A4:E4 and paste at A5. When both locations are inside the same total, does Excel shorten E6 from `=SUM(E2:E5)` to `=SUM(E2:E4)`?
DNA Calc `b0bf095da` shortened it in 2/2 fresh opens. E6 fell from 288,892.75 to 192,788.75 while the sum of individual references in H4 stayed at 288,892.75. Undo restored both, and Redo left out 96,104 again.

Open [warehouse42.xlsx](cases/warehouse42.xlsx) with the 1900 date system, then [stored42.xlsx](cases/stored42.xlsx) with 1904. Copy Storage!B2 from the second, use View → Switch Windows → warehouse42.xlsx and press Ctrl+V on Storage!B2. Does Excel keep January 5, 2027, keep serial 44930, or warn about the date systems?
DNA Calc `b0bf095da` kept 44930 silently in 2/2 fresh runs. [Reopening](cases/carry42b.xlsx) gave January 4, 2023 and a 375 bill for zero days. [Typing January 5, 2027](cases/correctb42.png) gave 19 days and 2,954.25.

In [bursary43.xlsx](cases/bursary43.xlsx), paste two lines of `Paid` from a plain-text editor at B3. Does Excel enforce the 1,000 Stop rule for external text, or allow the 1,175 total?
DNA Calc `b0bf095da` saved 1,175 in 2/2 fresh sessions. Circle Invalid Data flagged all three statuses after reopening. Ctrl+Enter and Replace All each blocked the pair in separate checks.

In [codes43.xlsx](cases/codes43.xlsx), do SUMIF and SUMIFS in Excel combine `007`, `07` and `7` even when both the Till range and all three criteria are text? Recalculate and compare E2:G5.
DNA Calc `b0bf095da` gave 205 for each code and 615 in total in both fresh reopens. SUMPRODUCT with equality gave 60, 105 and 40 for a total of 205.
