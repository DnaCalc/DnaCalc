# The entry form accepts a sale but leaves 38.25 out of the saved takings

**High · wrong saved takings.** A clerk fills in every field the App offers. The sale is confirmed, but the day’s total stays at 100. Chrome 143, prebuilt page `8404e287515833b4d410d62b2ec9939b819c10b4`.

1. In a fresh Grid paste these three rows at A1. With the pasted range selected, press Ctrl+T and accept Table1 with headers. The two Amount formulas are in place **before** Ctrl+T.

   ```tsv
   Item	Units	Price	Amount
   Tea	4	12.5	=B2*C2
   Cake	2	25	=B3*C3
   ```
2. Enter `=SUM(Table1[Amount])` in F2 and select F2. Open App builder → Create App page. Under Tables and charts choose **Form that adds rows to Table1**, then **Add Table1**. Under Add the selected cell, name F2 `Total` and add it. Choose Use the App. Alternatively open [this starting book](cases/ring0a.xlsx) in a fresh session and switch to App.
3. Enter `Milk`, `3` and `12.75` in [the three fields](cases/chargeind.png). Click Submit.
4. Switch to Grid. Check D4 and F2. Undo once and Redo once. Save As and reopen the download in a fresh session. Check the same cells and the App.

**Observed.** [“Added to Table1 as row 3.”](cases/chargeoutd.png) appears. The table includes Milk, 3 and 12.75, with an empty Amount. Only now does an Amount field appear for the next sale. Undo removes Milk. Redo restores the incomplete row. The [saved workbook](cases/ringb.xlsx) [reopens with D4 empty](cases/ringagainb.png). F2 still sums Table1[Amount] and returns 100.

**Expected.** The guide in `docs/design/front-end/MINI_APPS.md`, under “A form that adds a row to a list”, says “A column with a formula has no field: the new row calculates it.” The row needs `=B4*C4` and the total should be 50 + 50 + 38.25 = 138.25. If the App cannot extend the formula, the clerk needs to know before accepting the sale.

**Frequency.** 2/2 fresh builds of the workbook through Undo, Redo and reopening. Also reproduced from the attached starting book. In a fresh control, I created the table with D2:D3 empty, then typed `=B2*C2` in D2. It filled D3. The same form then [saved 38.25 and 138.25](cases/ringagainc.png). Only the control’s table definition contained a calculated column formula. In both cases the App initially offered the same three fields.

## The same omission skips a required payment

1. Open [genpaid10.xlsx](cases/genpaid10.xlsx) afresh on the same build. Paid in E2:E9 has decimal validation from zero to the amount in D, with Ignore blank off. Only the last payment uses a formula, `=D9-7.5`. It was entered through the form.
2. Switch to App. [There is no Paid field](cases/nopaida.png). Enter bill `A09`, branch `East`, due `1/2/2027` and amount `700`. Submit.
3. Return to Grid and save a copy. Reopen it and check E10.

The form [confirms row 9 and brings back Paid (required)](cases/accept700b.png) for the next bill. The [saved book](cases/lostpaidb.xlsx) has the rule through E10, but [E10 is empty](cases/empty700b.png) and all 700 is outstanding. The guide above requires a field when Ignore blank is off. The form should collect the payment or calculate it before accepting this bill. Reproduced 2/2 fresh opens through save and reopen.
