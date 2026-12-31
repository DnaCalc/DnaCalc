# The rate explanation ends at 9.25% for a payment calculated at 9%

**Confusion when checking a loan.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `8329dced3bab40bb999957d547e3484aab89471e`. The saved payments agree with the workbook settings.

1. In a fresh folder install the wheel following `docs/guide/libraries/python.md` and run [quote.py](cases/quote33/quote.py) with Python 3. Use the guide’s 250,000 loan over 240 months. Replace the fixed rate in B3 by `=B6+B7`, adding a base of 7.25% and a margin of 2%. Keep `=PMT(B3/12, B2, -B1)` in B4.
2. The script uses the guide’s application object to set the rate format and Workbook.PrecisionAsDisplayed before adding the formulas. It saves four offers and opens each in a fresh engine. After full calculation, compare the last line from `book.steps("B3")` with the first from `book.steps("B4")` and the value of B3.
3. Install the released npm archive as in `javascript.md` and run [quote.mjs](cases/quote33/quote.mjs) with Node beside the four files. For C#, create a .NET 10 console project with the released DnaCalc.Excel package as in `csharp.md`, use [Quote.cs](cases/quote33/Quote.cs) as Program.cs, put the files in the project directory and run `dotnet run`.
4. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc text whole.xlsx`, `dnacalc diff whole.xlsx` and `dnacalc print whole.xlsx --out whole.pdf`. Compare with normal.xlsx.

| Precision as displayed | Rate format | Last step of B3 | B3 in the payment steps | Printed payment |
|---|---|---:|---:|---:|
| [On](cases/quote33/whole.xlsx) | `0%` | 0.0925 | 0.09 | 2,249.31 |
| [On](cases/quote33/tenths.xlsx) | `0.0%` | 0.0925 | 0.093 | 2,297.77 |
| [On](cases/quote33/hundredths.xlsx) | `0.00%` | 0.0925 | 0.0925 | 2,289.67 |
| [Off](cases/quote33/normal.xlsx) | `0%` | 0.0925 | 0.0925 | 2,289.67 |

**Observed** — The first and last PDFs both show a rate of 9%. Both explanations of the rate end with `B6+B7 = 0.0925`. Payments differ by 40.36 a month. Only the payment’s steps show which rate went into PMT. The gap repeats at the next cell. In the first file the guide’s loop ends the payment calculation at 2249.3149, then the total starts with B4 at 2249.31.

**Expected** — The shared library guide recommends reading a cell’s steps to explain its number. The steps show the arithmetic before the workbook rounds the result. The guide should say where that explanation ends and tell readers to check the actual cell value and precision setting when tracing one calculation into the next. This matters even in automatic mode after a full calculation.

**Reproduction** — 2/2 fresh directories and local installations per language. Verified the saved rates, payments and totals in all eight workbooks, all eight PDFs and 24 formula matches.
