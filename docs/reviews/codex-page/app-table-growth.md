# The App counts a new sale in the total but leaves it out of the list

**High · wrong information on screen.** A shop checking its sales sees 6 units itemised against a total of 14. The worksheet still has all the data. Chrome 143, prebuilt page `bcae4175489657c662a36802b0fc2d3ad7ee1f03`.

1. Start with a blank book. Paste the following into A1, then press Ctrl+T and accept Table1 with headers.

   ```tsv
   Item	Sold
   Tea	2
   Milk	4
   ```
2. Enter `=SUM(Table1[Sold])` in D2 and select D2 again.
3. From the Grid menu choose App builder → Create App page. Expand Tables and charts under Worksheet sources and choose Add Table1.
4. Under Add a worksheet cell, enter `Total sold` as Control label for D2 and click Add selected cell. Run App. It shows Tea 2, Milk 4 and 6 in total.
5. Switch to Grid. Paste `Bread` and `8` together, separated by a tab, into A4:B4. Check that the table formatting extends to row 4 and D2 reads 14.
6. Switch to App. Try Undo and Redo there. Use File → Save As, open the download in a fresh page and choose App again.

**Observed.** The list still says “Rows 1–3 of 3” including the header. There is no next page. Undo takes the total back to 6 and Redo restores 14. The list stays the same. After reopen, the [Grid](cases/sales-grid.png) still shows Bread and [the App](cases/sales-app.png) still omits it. Open [sales.xlsx](cases/sales.xlsx) to compare directly.

**Expected.** Add Table1 offers the named table. The reader should see Bread 8 and all four rows when it grows. If the original rectangle is deliberately fixed, the reader needs an indication that the list now excludes part of Table1. Only the maker's dependency section gives the original range. The total is correct, 2 + 4 + 8 = 14.

**Frequency.** 2/2 fresh books through step 5 and switching to App. Checked Undo, Redo and reopening on the second. A separate four-column sales table also missed the appended row on reopen.

**Recheck on `8404e2875`.** The [original saved App](cases/legacy8.png) still shows only Tea and Milk. A new App made with Add Table1 showed Bread and 14 correctly through Undo, Redo and reopening. The current guide in `docs/design/front-end/MINI_APPS.md` explains that older pages hold a range. In a fresh open of the original workbook I removed the old Table1 from the page and added Table1 again. Bread appeared. Pasting Pie and 5 below the table then gave [four items and 19 on reopen](cases/fouritems.png).
