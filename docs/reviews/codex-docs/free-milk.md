# Checking for a missing price after XLOOKUP gives away six units of milk

**High for order entry.** Documentation gap in the direct function examples under `docs/guide/libraries/` at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the Python wheel as in the guide. Run [order.py](cases/order21/order.py) with Python 3. The guide’s milk lookup gives 21.99. Now leave the milk price empty, price tea explicitly at zero and keep bread at 18.50. Coffee has no row. Use 25 for any price still to be supplied.
2. Order six of each. In E the script calls XLOOKUP with 25 for an absent product. It also checks the returned price with ISBLANK and substitutes 25 for a blank. In F and G it performs the same check inside one formula, standalone and on the sheet. H calls ISBLANK on the price column before looking up the flag.
3. For Node install the release archive and run [order.mjs](cases/order21/order.mjs) beside [py-order.xlsx](cases/order21/py-order.xlsx). For C# start a new .NET 10 console project with DnaCalc.Excel from the two local packages. Copy py-order.xlsx into the project and use [Order.cs](cases/order21/Order.cs) as Program.cs. Run `dotnet run`. Each program repeats the calls and saves its own copy.
4. Compare E3:H3 and E6:H6 on reopening. To inspect the stored amounts use `dnacalc text py-order.xlsx` and `dnacalc diff py-order.xlsx` from linux-v0.3.0 at `f1f21a8a`.

| Six units each | Check returned price | Standalone formula | Worksheet | Check blanks first |
|---|---:|---:|---:|---:|
| Bread | 111 | 111 | 111 | 111 |
| Milk | **0** | 150 | 150 | 150 |
| Tea | 0 | 0 | 0 | 0 |
| Coffee | 150 | 150 | 150 | 150 |
| Total | **261** | 411 | 411 | 411 |

**Observed** — Direct XLOOKUP returns numeric zero for both milk and tea. ISBLANK is false for both. Inside the formula, ISBLANK can still identify the empty milk cell. All eight saved formulas match on recalculation, including the sum of the direct quotes.

**Expected** — The three guides introduce XLOOKUP using a complete price list. Readers need to know when a blank loses its meaning. The fourth argument covers absent products only. Even a separate blank check comes too late once the script has received a number. To preserve the distinction, test the source cells first or keep the check and lookup in one formula. This may be the intended difference between a returned value and a cell reference. The risk is following the direct example when some prices are pending.

**Reproduction** — 2/2 fresh installations and processes per language, using None, null and DnaCalcEmpty.Value respectively. All six saved files were byte-identical.
