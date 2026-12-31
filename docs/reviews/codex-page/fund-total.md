# The App lists 810 of expenses but gives a total of 560 in the printable schedule

**High · misleading expense report.** A treasurer can hand over an itemised statement that understates the expenses on it by 250. The underlying amounts and worksheet arithmetic are correct. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh session open [fund.xlsx](cases/fund.xlsx). The Fund slicer has Food selected. In Grid check E5, the table's Total Row. [Meals 490 and Water 70 give 560](cases/foodga.png). The formula is `=SUBTOTAL(109,[Spend])`. H2 sums all spending, 810.
2. Switch to App. Read the three Spend amounts and Total. Choose **Print summary…** and **Full schedule**. Compare the amounts in the Schedule, then Close.
3. Switch to Grid, click Travel on the slicer and check E5. Only Fuel at 250 is visible. Switch to App. Undo, then Redo. Save As.
4. In Grid use the slicer's Clear Filter button. Return to App.

**Observed.** Both [App](cases/foodaa.png) and [the print preview](cases/foodfullb.png) include Fuel at 250 between the two Food rows. Both give Total 560. On switching to Travel, [the same three lines now total 250](cases/travaa.png). Undo and Redo alternate between 560 and 250 without changing a single line. Neither report identifies a filter or marks which expenses count. Clearing the filter gives [810 for those same lines](cases/unfa.png).

**Expected.** The listed expenses come to 20 × 24.50 + 2 × 125 + 20 × 3.50 = 810. If the report carries over the worksheet's Food subtotal of 560, it should show just those two rows or identify that subtotal and which rows it covers. An unqualified Total underneath all three expenses implies all three count.

**Frequency.** 2/2 fresh opens through both filters, Full schedule with Food, history, Save As and clearing. Also seen while creating the App with Table Design → Total Row and Insert Slicer, then App builder → Tables and charts → Add Table1. On reopening the Travel download, the App and Chrome's PDF output both included 490, 250 and 70 with Total 250. No table resizing or new entries are needed.
