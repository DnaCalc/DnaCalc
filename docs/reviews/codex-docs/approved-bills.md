# Clearing draft offers erases 1,250 in approved charges and turns 450 due into an 800 credit

**Data loss.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. A missing warning in “Excel’s object model” in the library guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. Whether Excel also keeps the old column position is [unchecked](excel-questions.md).

1. In an empty folder install the release wheel as in `docs/guide/libraries/python.md`. Run [offer.py](cases/bills73/offer.py) with Python 3. It creates [bills.xlsx](cases/bills73/bills.xlsx) and opens it afresh for each trial. In the Bills table, Estimate is obsolete and Offer is to be cleared for new quotes. Approved holds 350, 500 and 400. The customer has paid 800.
2. In the column trial get the ListColumn by the name Offer. Keep both that object and its DataBodyRange. Delete the Estimate column by name. Compare the original range’s address with the range now returned by the Offer object.
3. Call ClearContents on the Offer object's DataBodyRange, calculate fully and save. Run `dnacalc get py-column.xlsx B6 B7 B8`, `dnacalc diff py-column.xlsx` and `dnacalc print py-column.xlsx --out statement.pdf`.
4. Compare `dnacalc print py-again.xlsx --out again.pdf` after looking up Offer by name again following the deletion. Also compare py-range.xlsx, which clears the range obtained in step 2 before deleting Estimate.

| [Keep the column object](cases/bills73/py-column.xlsx) | [Look up Offer again](cases/bills73/py-again.xlsx) |
|---|---|
| ![The three offers remain and Approved is empty, with a balance of minus 800](cases/bills73/column.png) | ![Offer is empty, Approved totals 1250 and the balance is 450](cases/bills73/again.png) |

**Observed** — Both ranges start at C2:C4. When Estimate goes, the original range follows Offer to B2:B4. The ListColumn changes its name to Approved and still returns C2:C4. ClearContents succeeds, removing every approved amount. The formula `=SUM(Bills[Approved])` correctly totals the empty column as zero. All three formulas pass diff. In the Python replace trial, writing new offers of 200, 300 and 400 through the same object overwrites the approved amounts and leaves a plausible 100 due.

**Expected** — An object obtained by the name Offer should keep identifying Offer or refuse the write. Readers need to know that deleting an earlier column can make that object refer to a different field. Getting Offer again by name, keeping its original DataBodyRange or clearing before deletion preserved all three approved charges.

**Other languages** — Start with bills.xlsx in each fresh folder. Follow javascript.md to install the npm archive and run [offer.mjs](cases/bills73/offer.mjs) with Node. For C# add DnaCalc.Excel from the two local packages to a new .NET 10 console project, use [Offer.cs](cases/bills73/Offer.cs) as Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands, place [offer.c](cases/bills73/offer.c) and bills.xlsx there and run `cc offer.c $(pkg-config --cflags --libs dnacalc) -o offer && ./offer`.

**Reproduction** — 2/2 fresh folders per language. C, Python, Node and C# produced byte-identical workbooks for each of column, again and range. Checked the stored columns and amounts, reopened results, 30 PDFs and 90 formula matches.

## A retained table row also changes which payment is corrected

1. Run [rows.py](cases/bills73/rows.py) with the wheel installed and bills.xlsx beside it. Get the second ListRow, Milk, and its Range. Delete the first row, Tea, then correct Milk’s receipt from 500 to 450.
2. Compare `dnacalc get receipt-row.xlsx E2 E3 B7` with the same read of receipt-range.xlsx.

**Observed** — The [ListRow](cases/bills73/receipt-row.xlsx) now points to Bread. Its 200 becomes 450 while Milk stays at 500, leaving a credit of 50. The [original Range](cases/bills73/receipt-range.xlsx) follows Milk and leaves the correct 250 due. Finding Milk again in the first row works too. Reproduced in 2/2 fresh folders with six additional PDFs and 18 matching formulas.
