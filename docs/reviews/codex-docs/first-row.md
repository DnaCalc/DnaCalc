# A C# sales function receives only the first day of a three-day range

**High — the saved total leaves out 1,100 of 1,350.** Guide gap on Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guide at `0534775bedf796b5afb47e639b531693aaef93b3`.

1. Start a new .NET 10 console project in an empty folder. Follow `docs/guide/libraries/csharp.md` using the two released 0.3.1 NuGet packages as the only package source. Add DnaCalc.Excel, put [Receipts.cs](cases/receipts/Receipts.cs) in Program.cs and run `dotnet run`.
2. The program writes three days of sales from two counters to A1:B3. The rows are 100 and 150, 200 and 250, 300 and 350. Compare a registered sum taking `double[]` with one taking `double[,]` and with worksheet SUM. A fourth function counts the items it receives as `object[]`.
3. Compare the same calculations for one row and one column. The program saves, registers the functions in a new engine, opens the file and calculates in full. To inspect the saved figures separately run `dnacalc text receipts.xlsx` on the [output](cases/receipts/receipts.xlsx).

| Input range | DAY_SUM using double[] | ALL_SUM using double[,] | SUM | Items received as object[] |
|---|---:|---:|---:|---:|
| A1:B3 | **250** | 1,350 | 1,350 | **2** |
| A1:B1 | 250 | 250 | 250 | 2 |
| A1:A3 | 600 | 600 | 600 | 3 |

**Observed** — Extending the first row to include two more days leaves the function's answer unchanged. No warning or error reaches the caller. All six source values are present in the saved workbook.

**Expected** — “Functions” describes a one-dimensional array as one column. “A function of your own” says the parameter type converts the cell contents. Neither explains the reverse conversion when the worksheet supplies a rectangle. This may be intentional. Tell readers that a single column arrives whole, but extending it to several columns gives the first row alone. Use a two-dimensional parameter to receive every amount, or to check dimensions before summing.

**Reproduction** — 2/2 fresh projects with separate installs and processes. Both the saved results and the full recalculations matched the table each time.
