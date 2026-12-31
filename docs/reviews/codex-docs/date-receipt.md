# A date note becomes 46,380 in receipts when just one row matches

**High — a script can save a large cash total with no payment.** Documentation gap in the library guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`. Python, Node and C# on Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the wheel as in `docs/guide/libraries/python.md` and run [receipts.py](cases/receipts19/receipts.py) with Python 3. The input column contains a promised payment date as text, `"24 Dec 2026"`, and two actual receipts of 200 and 125.
2. The program uses the guide's direct functions, standalone formula and workbook. Select the first row, the first two rows and all three in turn. Compare `e.SUM(e.FILTER(receipts, include))` with `=SUM(FILTER(A2:A4,B2:B4))` using the same values and selection. Repeat the direct call with a one-item list whenever FILTER returns a single item.
3. Run `dnacalc text py-receipts.xlsx` on [the saved file](cases/receipts19/py-receipts.xlsx). Check the quotes around A2 and the three totals in E2:G2. Run `dnacalc diff py-receipts.xlsx`.
4. For Node install the release archive as in `javascript.md` and run [receipts.mjs](cases/receipts19/receipts.mjs) with Node beside py-receipts.xlsx. For C# put the same workbook in a new .NET 10 console project with DnaCalc.Excel from the two local packages as in `csharp.md`. Use [Cash.cs](cases/receipts19/Cash.cs) as Program.cs and run `dotnet run`. Both programs redo the direct calls and the standalone formula, save and reopen.

| Included rows | Direct calls | Standalone formula | Sheet | Direct with list preserved |
|---|---:|---:|---:|---:|
| Promise only | **46,380** | 0 | 0 | 0 |
| Promise and 200 | 200 | 200 | 200 | 200 |
| All three | 325 | 325 | 325 | 325 |

**Observed** — Adding a payment of 200 makes the direct total drop from 46,380 to 200. With one match FILTER hands the script a string. SUM reads that argument as a date serial. With two matches it receives rows and ignores the same text. The saved 46,380 is a constant. All three worksheet formulas pass diff.

**Expected** — With no money received, the direct calculation should be usable to obtain the same zero as the worksheet. The guides explain how to supply arrays but leave out how the return type changes with the number of results. Each function's behavior in isolation may be intentional. Warn readers combining functions to keep a one-item result in a list when it represents a column, or use a single formula for the whole calculation.

**C check** — Unpack the release and set both environment variables as in `c.md`. Put [receipts.c](cases/receipts19/receipts.c) in the unpacked directory and run `cc receipts.c $(pkg-config --cflags --libs dnacalc_functions) -o receipts && ./receipts`. Passing the one-row FILTER table to SUM as a DNA array gives 0. Passing its only cell gives 46,380.

**Reproduction** — 2/2 fresh folders and processes per language, including two C builds. All six saved workbooks from Python, Node and C# were byte-for-byte identical.
