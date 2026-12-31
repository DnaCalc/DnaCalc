# The last sale disappears from the invoice when the table filters on Amount

**High.** A clerk can send an invoice for 450 after recording 825 in sales. A second sale brings back the first and disappears in its place. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `416aede2009f95859df2640ae78ddcfd5d7de0b6`. This is a missing instruction for filtered invoices. [Excel's handling of the new row is unverified](excel-questions.md).

1. In a fresh directory put the released CLI on PATH. Copy [amount.xlsx](cases/order59/amount.xlsx) and [units.xlsx](cases/order59/units.xlsx) here. The table charges 75 per unit. The filter on Amount keeps positive sales and excludes a return. E7 sums visible charges. E8 independently sums positive charges. Both start at 450.
2. Follow the script steps in `docs/guide/LINUX.md`. Run `dnacalc set amount.xlsx A5 5 --out new.xlsx` and `dnacalc get new.xlsx B5 E7 E8`. This one entry adds five units immediately below the table.
3. Run `dnacalc recalc new.xlsx --out checked.xlsx`, `dnacalc diff checked.xlsx` and `dnacalc print checked.xlsx --out checked.pdf`. Repeat from units.xlsx, which filters on positive Units. At a fixed positive price the filters select the same orders.
4. On another fresh copy of amount.xlsx use `dnacalc tui amount.xlsx --locale en-US` at 126 columns by 26 rows. From A1 press Down three times to A5, type `5` and press Enter. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q. In separate trials enter `2` or `-2` at A6 before saving. For the single sale also try Up, `/`, type `Reapply Filter`, press Enter and save.

| New units | Invoice with Amount > 0 | Invoice with Units > 0 | Positive charges |
|---|---:|---:|---:|
| [5](cases/order59/cli-amount-5.xlsx) | **450** | 825 | 825 |
| [5 then 2](cases/order59/grid-amount-5_2.xlsx) | **825** | 975 | 975 |
| 5 then −2 | 825 | 825 | 825 |
| 5 then Reapply | 825 | 825 | 825 |

**Observed** — In the first trial the saved table and its filter both extend through B5. B5 calculates to 375 and row 5 is marked filtered out along with the return in row 3. The PDF lists only 150 and 300. All seven formulas match, including the subtotal of 450. Adding another row updates visibility for the preceding sale. Full calculation alone does not.

**Expected** — If the new row is filtered as part of entry, the comparison should use its calculated amount. The terminal introduction in `docs/user/README.md` and the Linux script sequence need to tell readers when to apply the filter again. The skinning catalogue describes Reapply Filter as using current data. Use it inside the table after the last entry, before printing. For scripts, check sales with SUMIF on Amount or apply the condition again through the object model. A successful diff only confirms agreement with the saved answers.

**Reproduction** — 2/2 fresh folders per route. [sales.py](cases/order59/sales.py) makes the inputs with the published wheel and compares entry, full calculation and applying the same filter again. Run [type_sales.py](cases/order59/type_sales.py) with Python 3 and pexpect for the terminal. After installing the local npm archive run [sales.mjs](cases/order59/sales.mjs) with Node. In a fresh .NET 10 console project with the two local packages and DnaCalc.Excel referenced, use [Sales.cs](cases/order59/Sales.cs) as Program.cs and run `dotnet run` beside the inputs.

All five routes agreed. Reapplying also restored 975 after two sales in Python. Across 100 files including the original inputs, recalculations, Undo and Redo, all 756 formulas matched and all 100 PDFs followed the saved visibility. In 28 of those files a positive sale was missing from the invoice.

## A held order also reaches the dispatch list

1. In a fresh folder start with [exclude.xlsx](cases/order59/exclude.xlsx). Dispatch in column C says Hold for more than four units and Send otherwise. The filter excludes Hold. Only A1:B8 goes to the warehouse. The visible orders are two and four units worth 450 in all.
2. Run `dnacalc set exclude.xlsx A5 6 --out cli-exclude-6.xlsx`, `dnacalc get cli-exclude-6.xlsx C5 B8 B9` and `dnacalc print cli-exclude-6.xlsx --out dispatch.pdf`. Compare [the saved list](cases/order59/cli-exclude-6.xlsx) with [include.xlsx](cases/order59/include.xlsx), which selects Send, and [quantity.xlsx](cases/order59/quantity.xlsx), which selects up to four units. Use fresh output names.
3. Try three units instead of six. Also repeat the terminal steps above with each input and quantity, with and without Reapply Filter. [dispatch.py](cases/order59/dispatch.py) creates the three originals and runs the entry and reapplication tests in Python.

| New entry | Exclude Hold | Select Send | Units ≤ 4 | Expected dispatch |
|---|---:|---:|---:|---:|
| 6 marked Hold | **900** | 450 | 450 | 450 |
| 3 marked Send | 675 | [**450**](cases/order59/grid-include-3.xlsx) | 675 | 675 |

The first PDF lists the six units and says **Ship now 900**. The saved status beside the order is Hold, outside the print area. Conversely, selecting Send drops the new three units even though the saved status says Send. The two statuses are the only possible results. All three filters agree after applying the same conditions again.

**Reproduction** — 2/2 fresh folders per route, including 24 terminal sessions. In these 66 additional files all 648 formulas passed diff. Twelve PDFs gave the wrong dispatch total. Filtering on the entered quantity worked throughout.

## Pasting the day's orders can hide the entire batch

**High for dispatch.** Same Linux releases, guides at `b0bf095da98eb7e12151ec911259a33ff1259d26`.

1. In a fresh folder put the CLI on PATH. Copy [in-4.xlsx](cases/batch60/in-4.xlsx) to orders.xlsx. It selects Send. Run `dnacalc tui orders.xlsx --locale en-US` at 126 columns by 26 rows. The warehouse starts with 450 to ship. The next three orders are in G14:G16. Three units and one unit may ship. Six must wait.
2. Press Ctrl+G, type `G14:G16`, press Enter and Ctrl+C. Press Ctrl+G, type `A5`, press Enter and Ctrl+V. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get orders.xlsx C5 C6 C7 B11 B12`, `dnacalc diff orders.xlsx` and `dnacalc print orders.xlsx --out orders.pdf`. The print area ends at row 11. B12 checks the quantities independently.
4. Repeat from [out-4.xlsx](cases/batch60/out-4.xlsx), which excludes Hold, then [qty-4.xlsx](cases/batch60/qty-4.xlsx), which selects up to four units. Finally use [qty-7.xlsx](cases/batch60/qty-7.xlsx). This last table already includes A5:A7, each with one unit. In separate trials, before saving, go to A2 with Ctrl+G and use `/`, `Reapply Filter`, Enter.

| Destination | Saved Ship now | After Reapply |
|---|---:|---:|
| New rows, select Send | [450](cases/batch60/in-4-copy-once.xlsx) | 750 |
| New rows, exclude Hold | [1,200](cases/batch60/out-4-copy-once.xlsx) | 750 |
| New rows, quantity at most four | 750 | 750 |
| Existing rows, quantity at most four | 1,200 | [750](cases/batch60/qty-7-copy-reapply.xlsx) |

**Observed** — The first PDF omits all three new orders. The second releases all three. In both files C5:C7 says Send, Hold, Send, and B12 gives 750. The same paste into existing rows can leave the previous visibility in place even for a filter on the entered numbers.

**Expected** — Ship 450 plus 225 and 75. A reader needs to know to reapply the filter after the batch, even when the filter uses the entered quantities. The last row of the comparison illustrates an existing selection that needs refreshing. I have not checked automatic refresh in Excel.

**Reproduction** — 2/2 fresh folders per row. Pasting the three lines as terminal text gave the same totals as copying cells. The four starting files and three linked results were byte-identical between runs. Across 180 terminal sessions including typing, Undo and Redo, all 2,408 formula checks passed. The 180 PDFs followed the saved visibility. All 36 Reapply trials gave 750.
