# Select All Dependents skips the milk bill after a milk price increase

**High for billing scripts and manual review.** South’s four units now cost 1,000. A script that updates the bills identified by DNA Calc leaves South at **600**. The worksheet total is correct. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `531b8e983f5e5cd1b51f8c2d9ec3e008ffdf7bb3`.

## Review the price change in the terminal

1. In an empty folder put the released CLI on PATH. Copy [spill.xlsx](cases/review70/spill.xlsx) to orders.xlsx. Run `dnacalc skin catalogue --json` and find Select All Dependents. Run `dnacalc tui orders.xlsx --locale en-US` at 126 columns by 26 rows.
2. North buys tea in row 2. South buys milk in rows 3 and 4. B6:B7 holds the bills already issued. F6:F7 calculates the current amounts. E2 contains `=XLOOKUP(C2:C4,A2:A4,B2:B4)`. Its three prices fill E2:E4. Each charge multiplies that row’s quantity and price.
3. Press Ctrl+G, type `B2`, press Enter, type `250` and press Enter. The old milk price was 150. Go to B2 again with Ctrl+G. Press `/`, type `Select All Dependents` and press Enter. Check Count and Sum. Press Ctrl+B to mark the selected cells in bold. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Run `dnacalc get orders.xlsx B2 B7 E3 F3 F4 F7` and `dnacalc print orders.xlsx --out orders.pdf`. Compare the bold figures with the two changes in South’s charges. On a fresh copy after the same price edit, go to F7 and use Select All Precedents instead.
5. Repeat with [separate.xlsx](cases/review70/separate.xlsx), which looks up each row separately, and [index.xlsx](cases/review70/index.xlsx), which keeps the single lookup but uses `INDEX(E2#,2)` and `INDEX(E2#,3)` for South’s prices. [trace_bills.py](cases/review70/trace_bills.py) runs the terminal checks with Python 3 and pexpect beside the three inputs.

**Observed** — From B2 the status shows Count 3 and Sum 585 both before and after the change. Only E2, F2 and F6 are [marked](cases/review70/spill-after.xlsx). All three concern tea. The selection misses both changed charges, 750 and 250, and the 1,000 total. Going backwards from F7 selects D3:F4 and stops there, missing B2. Both controls include South’s total going forward and the price going back. The script also checks the [separate issue with a multi-cell selection](crate-review.md) by starting from E2:E4. The missed bill here occurs with only B2 selected.

![The only bold amounts are the tea price, its charge and North’s unchanged total. South’s 600 bill sits beside a total of 1000.](cases/review70/marked-crop.png)

## Update the bills identified by the library

1. In a fresh folder install the local wheel as in `docs/guide/libraries/python.md`. Run [bills.py](cases/review70/bills.py) with Python 3. It builds all three inputs, opens each in a fresh engine and calculates fully before and after changing B2. It asks for B2’s Dependents, then updates each issued bill if its total intersects that range.
2. For JavaScript install the local npm archive following javascript.md and run [bills.mjs](cases/review70/bills.mjs) with Node beside the inputs. For C# add DnaCalc.Excel from both local packages in a fresh .NET 10 console project. Copy in the three inputs, use [Bills.cs](cases/review70/Bills.cs) as Program.cs and run `dotnet run`.
3. Run `dnacalc get spill-py.xlsx B7 F7`, `dnacalc diff spill-py.xlsx` and `dnacalc print spill-py.xlsx --out bills.pdf`. Repeat for the other two layouts and the node and cs outputs.

| How the charges read the prices | Totals found from B2 | Updated South bill | South total |
|---|---|---:|---:|
| [E3 and E4 below one lookup](cases/review70/spill-py.xlsx) | North only | **600** | 1,000 |
| One lookup per row | Both | 1,000 | 1,000 |
| INDEX on E2# | Both | 1,000 | 1,000 |

**Expected** — Both the released catalogue and `docs/guide/skinning/catalogue.json` describe finding formulas at every level. F3 and F4 read prices supplied by E2, which reads B2. The trace should reach F7 through those prices. Including North is understandable because the lookup reads the whole list. Omitting South makes it unsafe to use the selection as a list of bills to review. The catalogue and library object model guides should warn that following a calculation can stop at a cell filled by another formula. Compare all invoice totals before and after changing a price. All six formulas in the first file pass diff. That check leaves the issued amount in B7 untested because it is a number saved by the script.

**Reproduction** — 2/2 fresh directories per language and terminal route. The three language outputs matched byte for byte for each layout. Verified 24 terminal sessions, 48 PDF pages and 320 formula matches. In both runs of [variants.py](cases/review70/variants.py) each of four formulas, including the Python guide’s SORT, missed the second and third results in both directions. All 12 INDEX checks and 12 individual lookup checks per run passed. [Excel’s tracing behaviour is unverified](excel-questions.md).
