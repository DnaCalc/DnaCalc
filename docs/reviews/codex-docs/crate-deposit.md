# Adding bread to the order removes the milk crate deposit

**High for billing.** The library examples need a warning about looking up several items and several charges together. The spreadsheet result may match Excel. [Excel question](excel-questions.md) pending. Linux x64, guides at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. In an empty folder put the released CLI on PATH with [milk.xlsx](cases/crate67/milk.xlsx). This extends the bread and milk XLOOKUP example in `docs/guide/libraries` to two charges per item. Milk costs 100 plus a refundable 150. Bread costs 75 with no deposit.
2. Run `dnacalc get milk.xlsx B5 B6 B7 B8 B9` and `dnacalc print milk.xlsx --out milk.pdf`. F2 lists the items marked TRUE with `=FILTER(A2:A3,D2:D3)`. H2 asks for both charges with `=XLOOKUP(F2#,A2:A3,B2:C3)`. B5 totals that result with `=SUM(H2#)`.
3. Run `dnacalc set milk.xlsx D3 TRUE --out extra.xlsx`. Repeat get and print on [extra.xlsx](cases/crate67/extra.xlsx) with a new output name. Run `dnacalc diff extra.xlsx`. Look at the Deposit column on the right of each printout.
4. Run `dnacalc set extra.xlsx D3 FALSE --out restore.xlsx` and repeat get on restore.xlsx. The only change each time is whether bread is ordered.

| Order | Returned charges in H2# | Bill B5 | Separate lookups B7 | SUMIF check B8 |
|---|---|---:|---:|---:|
| [Milk](cases/crate67/bill-milk.png) | 100 and 150 across one row | 250 | 250 | 250 |
| [Milk and bread](cases/crate67/bill-extra.png) | 100 and 75 down one column | **175** | 325 | 325 |
| Milk again | 100 and 150 across one row | 250 | 250 | 250 |

**Observed** — Ordering bread reduces the bill by 75. The source still has the deposit. B9 shows that the result lost a column. All seven formulas pass diff. Combining the steps into B6, `=SUM(XLOOKUP(FILTER(A2:A3,D2:D3),A2:A3,B2:C3))`, drops the deposit even for milk alone and gives **100**.

**When the deposit is pending** — On a fresh copy, run `dnacalc set milk.xlsx C2 '=NA()' --out pending.xlsx`, then `dnacalc set pending.xlsx D3 TRUE --out added.xlsx`. Repeat get, diff and print for both. B5 changes from #N/A to **175** while C2, B7 and B8 still say #N/A. Reproduced in 2/2 separate folders with all eight formulas matching in each file.

**Expected** — Collect 250 for milk and 325 for both. The examples show a single lookup key and a single price column. Readers extending them need to know that a list of keys can return only the first charge per item even when two columns are requested. A single value and a one-item array can give different totals. Looking up each column separately as in B7, or each product individually, included every charge.

## Repeat with the library examples

1. Install the local wheel and npm archive as in python.md and javascript.md. Run [order.py](cases/crate67/order.py) with Python 3 to make milk.xlsx, then [order.mjs](cases/crate67/order.mjs) with Node beside it.
2. In a fresh .NET 10 console project add DnaCalc.Excel from both local packages as in csharp.md. Copy milk.xlsx there and use [Order.cs](cases/crate67/Order.cs) as Program.cs. Run `dotnet run`. Both input arrays in the C# lookup have explicit rows and columns.
3. Follow c.md through the directory and export commands. Put milk.xlsx and [order.c](cases/crate67/order.c) there. Run `cc order.c $(pkg-config --cflags --libs dnacalc) -o order && ./order`.

All four languages read the same worksheet totals. Passing the result of FILTER directly to XLOOKUP in Python, Node and C# gives 250 for milk, then 175 for both. C passes the FILTER table as an array and gives 100, then 175, like B6. Passing each item separately gives 250 and 325 in all four.

**Reproduction** — 2/2 fresh installations or extractions per language. Checked 22 PDFs and 154 formula comparisons across the two runs. In both runs of [baskets.py](cases/crate67/baskets.py), the combined lookup matched all six single-item orders and missed deposits on all 57 multi-item orders. Separate lookups matched all 63.
