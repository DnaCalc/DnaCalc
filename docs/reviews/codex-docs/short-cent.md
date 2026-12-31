# Paying exactly the quoted instalment can leave the account one cent short

**Wrong data in payment instructions.** Documentation gap in the Python, JavaScript, C# and C guides under `docs/guide/libraries` at `09ef964092a49686e6350d52587d5b7d400c2697`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the released wheel following the Python guide. Run [quote.py](cases/quote53/quote.py) with Python 3. Use the guide’s PMT example with a purchase of 1,200.50 over four months at zero interest. Compare `round(book["B4"], 2)`, the standalone formula’s `shown("#,##0.00")` and the worksheet’s formatted B4.
2. The amount due for this instalment is `=ROUND(B4,2)`. Enter the Python quote as Received in B6. Check the outstanding amount and status. The script also saves [a second copy](cases/quote53/rounded.xlsx) using `engine.ROUND(book["B4"], 2)` for the quote.
3. In the same folder install the released npm archive as in the JavaScript guide. Run [quote.mjs](cases/quote53/quote.mjs) with Node. It opens [python.xlsx](cases/quote53/python.xlsx) and pays the amount from the JavaScript example’s `toFixed(2)`. Compare [node.xlsx](cases/quote53/node.xlsx).
4. In a fresh .NET 10 console project add DnaCalc.Excel from the two local packages. Use [Quote.cs](cases/quote53/Quote.cs) as Program.cs, copy python.xlsx beside it and run `dotnet run`. It pays the C# example's F2 quote.
5. In the unpacked C package set the paths from `c.md`. Run `cc quote.c $(pkg-config --cflags --libs dnacalc_functions) -o quote && ./quote` with [quote.c](cases/quote53/quote.c). Use the middle line's two-place quote with `dnacalc set python.xlsx B6 300.12 --out native.xlsx`.
6. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc diff python.xlsx` and `dnacalc print python.xlsx --out python.pdf`. Repeat for the other four files with distinct output names.

| Quote used for Received | Raw PMT | Received | Printed amount due | Status |
|---|---:|---:|---:|---|
| Python round, C# F2, C %.2f | 300.125 | **300.12** | 300.13 | Short |
| JavaScript toFixed | 300.125 | 300.13 | 300.13 | Paid |
| Python engine.ROUND | 300.125 | 300.13 | 300.13 | Paid |

**Observed** — The Python guide’s own two ways of presenting the payment disagree. The shortfall is exactly 0.01 after rounding the balance to cents. The controls 1,200 and 1,201.50 give matching quotes of 300 and 300.38 in all four languages.

**Expected** — A quote used as payment instructions should match the workbook’s amount due. The engine returns the same exact 300.125 throughout. At that halfway point Python, C# and C round to even here. The sheet rounds up. Explain the distinction when showing how to print money. Where the sheet sets the amount due, read its rounded value or use the library’s ROUND first. This test concerns one instalment, before any final balance adjustment.

**Reproduction** — 2/2 fresh directories and processes per language. All ten files retained their balances through full calculation and print, with 40 matching formulas. In each directory run [batch.py](cases/quote53/batch.py) then [batch.mjs](cases/quote53/batch.mjs) to repeat with prices from 1,000.50 through 1,999.50 in steps of one. All 1,000 cases deliberately land on half cents. Python’s quotes leave **500** instalments short, Node’s leave zero. All four batch files passed 2,001 formula checks apiece.
