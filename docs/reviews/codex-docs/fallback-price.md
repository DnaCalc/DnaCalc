# Ten teas cost nothing when the default price comes from a cell

**High for invoicing.** A guide to using the lookup result in a total should flag this difference. Whether Excel does the same is [unverified](excel-questions.md). Linux x64, guides at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`.

1. Put [order.xlsx](cases/fallback67/order.xlsx) in a fresh folder with the released CLI on PATH. A2:B3 lists milk at 100 and bread at 75. The order in C2:D4 is for two milks, one bread and ten teas. Tea has no row in the list. E2 holds the default unit price, 25.
2. Run `dnacalc get order.xlsx B6 B7 B8 B9 B10 D8 E8 --json`, `dnacalc diff order.xlsx` and `dnacalc print order.xlsx --out order.pdf`. Compare Invoice at the left with the three charges at the right.
3. Run `dnacalc set order.xlsx E2 50 --out raised.xlsx` and `dnacalc set order.xlsx E2 '=NA()' --out hold.xlsx`. Repeat the three checks with each new file and a fresh PDF name.
4. In Bash run `dnacalc set order.xlsx B6 '=SUMPRODUCT(D2:D4,XLOOKUP(C2:C4,A2:A3,B2:B3,25))' --out fixed.xlsx`. Check B6 again. Only the last argument of XLOOKUP has changed from E2 to its value.

| Default in E2 | Tea on the printed order | Invoice B6 | Per item B8 | Direct library calls |
|---|---:|---:|---:|---:|
| [25](cases/fallback67/bill-order.png) | 250 | **275** | 525 | 525 |
| [50](cases/fallback67/bill-raised.png) | 500 | **275** | 775 | 775 |
| [#N/A](cases/fallback67/bill-hold.png) | #N/A | **275** | #N/A | #N/A |

**Observed** — B6 is `=SUMPRODUCT(D2:D4,XLOOKUP(C2:C4,A2:A3,B2:B3,E2))`. It charges for milk and bread only. With the literal 25 it gives 525. Replacing E2 with E2+0 in B7 also gives 525 and follows subsequent changes to [50](cases/fallback67/raised.xlsx) and [#N/A](cases/fallback67/hold.xlsx). Even SUM around the original lookup in B10 counts the default in its unweighted total. No links, custom functions or blank prices are involved.

**Expected** — Include the default for each unlisted item, or preserve the error when that price is pending. The XLOOKUP example and function listing in the library guides introduce the `if_not_found` argument. Readers need to know that giving it a cell reference inside SUMPRODUCT can silently omit those units. Reading the value first in a script, or looking up one item per row as in D6:D8, kept every charge here.

## Repeat in the libraries

1. Install the wheel and npm package as in `docs/guide/libraries/python.md` and `javascript.md`. Run [order.py](cases/fallback67/order.py) with Python 3 in a new folder. Beside the resulting order.xlsx, higher.xlsx and pending.xlsx run [order.mjs](cases/fallback67/order.mjs) with Node.
2. In a fresh .NET 10 console project add DnaCalc.Excel from both local packages as in csharp.md. Copy the three files there and use [Order.cs](cases/fallback67/Order.cs) as Program.cs. Run `dotnet run`.
3. Follow c.md through the directory and export commands. Put the three files and [order.c](cases/fallback67/order.c) there. Run `cc order.c $(pkg-config --cflags --libs dnacalc) -o order && ./order`.

All four read 275 in B6 after full calculation. Each also passes the three prices returned by a direct XLOOKUP call into SUMPRODUCT and gets the last column above. The Python formula preview reports no problems at either numeric price. The steps calls in Python, Node and C# stop at “this answer has no value” for B6.

**Reproduction** — 2/2 fresh installations or extractions per language. All 344 formula comparisons matched across 24 printed orders. In each run of [triples.py](cases/fallback67/triples.py), at each of three default prices, all eight baskets without tea were correct. All 19 with tea omitted its charge. The separate calls and E2+0 agreed with independent arithmetic on all 81.
