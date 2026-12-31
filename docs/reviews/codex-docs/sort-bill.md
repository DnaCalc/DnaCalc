# Sorting orders by units in C# puts product names under Due and prints a zero bill

**High for billing and dispatch.** The saved file reports 4,500 units instead of 60. Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh .NET 10 console project add DnaCalc.Excel as in `docs/guide/libraries/csharp.md` with both release packages available locally. Copy in [orders.xlsx](cases/sort84/orders.xlsx), put [Bills.cs](cases/sort84/Bills.cs) in Program.cs and run `dotnet run`.
2. Start with Milk, Tea and Bread at 10, 30 and 20 units. Each costs 75 per unit. Using the guide’s Application and Range, sort A2:C4 using B2 as the key. The headings and SUM totals are outside the selection. The program reopens the original for each trial.
3. With the released CLI on PATH run `dnacalc print up.xlsx --out up.pdf`, `dnacalc get up.xlsx B5 C5` and `dnacalc diff up.xlsx`. Compare upColumns.xlsx, which adds only `Orientation: Excel.XlSortOrientation.xlSortColumns`.
4. Compare default.xlsx with columns.xlsx the same way, using fresh PDF names. Both specify descending order. Compare rows.xlsx, which explicitly gives xlSortRows, with default.xlsx.

| Sort call | Omit Orientation | Specify xlSortColumns |
|---|---|---|
| Key alone, ascending | [Zero due](cases/sort84/up.xlsx) | [4,500 due](cases/sort84/upColumns.xlsx) |
| | ![Product names in Due, 4,500 units](cases/sort84/up-crop.png) | ![Orders in increasing quantity, 60 units](cases/sort84/upColumns-crop.png) |
| Key and descending order | [60 due](cases/sort84/default.xlsx) | [4,500 due](cases/sort84/columns.xlsx) |
| | ![Amounts in Units and quantities in Due](cases/sort84/default-crop.png) | ![Tea, Bread, Milk with the original charges](cases/sort84/columns-crop.png) |

**Observed** — The C# method reports xlSortRows as its default. It sorts across the sheet using row 2. Ascending puts all three names into C, so SUM finds no amounts. Descending swaps the numbers in B and C, leaving the names in place. Neither call reports a problem. Both totals pass diff in every file. Explicit xlSortRows gives the same saved bytes as omitting the orientation on the descending sort.

**Expected** — Sorting the three orders by quantity should keep each charge under Due. The shared guide promises the same answers across languages. Here the C# signature supplies a direction that the two-argument calls in C, Python and Node leave out. Explain in the object model section that C# callers who want the largest order first should specify xlSortColumns. The label xlSortRows can be particularly confusing when the reader wants to reorder rows. [Excel’s own default](excel-questions.md) is unchecked.

**Compare the other libraries** — In separate fresh folders follow python.md for the wheel and run [bills.py](cases/sort84/bills.py) with Python 3 to generate the original and try both directions. Copy orders.xlsx beside [bills.mjs](cases/sort84/bills.mjs) and run it with Node after installing the local npm archive as in javascript.md. For C follow c.md through unpacking and setting the two environment variables. Put orders.xlsx and [bills.c](cases/sort84/bills.c) in the unpacked directory and run `cc bills.c $(pkg-config --cflags --libs dnacalc) -o bills && ./bills`. C, Node and Python all give Tea first and 4,500 due with the key and descending order alone. With just the key, Python gives Milk first and 4,500 due.

**Reproduction** — 2/2 independent directories and installations per language. Compared 20 PDFs, 40 matching formulas and all reopened cells in A2:C5. The three descending results outside C# were byte-identical to columns.xlsx. Python’s ascending result matched upColumns.xlsx. In two further projects using [Keys.cs](cases/sort84/Keys.cs) as Program.cs, B2, B3, B4 and even B2:B4 as the key all gave 60 due descending and zero ascending by default. All eight explicit xlSortColumns trials per project kept 4,500.
