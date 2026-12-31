# A missing price becomes a credit of 2,146,826,031 when copied in C#

**High for invoices and reports.** Documentation gap in the shared library README and C# guide at `56909d80981e241045f79a959738f1271cc5b022`. Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. Create a new .NET 10 console project in an empty folder. Add DnaCalc.Excel as in `docs/guide/libraries/csharp.md` using the two released packages as the only feed. Use [Bill.cs](cases/bill39/Bill.cs) as Program.cs. Run `dotnet run`.
2. The program puts the guide’s milk lookup between two charges of 150 and 65. In [missing.xlsx](cases/bill39/missing.xlsx) the list has only bread and rice. Check the two C# reads of A3. The workbook gives ExcelErrorNA. The application’s Range.Value2 gives the integer **−2146826246**.
3. Read the three charges through Value2 and assign the result unchanged to B2:B4 through Value2. Do the same in D one charge at a time. For C use `book["C2:C4"] = book["A2:A4"]`. Compare the row 5 totals. Each uses IFERROR around SUM to show Hold until every price is available.
4. Run `dnacalc text missing.xlsx`, `dnacalc diff missing.xlsx` and `dnacalc print missing.xlsx --out missing.pdf` with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Repeat with [division.xlsx](cases/bill39/division.xlsx) and [priced.xlsx](cases/bill39/priced.xlsx).

| Source price | Live bill | Value2 block | Workbook block | Value2 one at a time |
|---|---:|---:|---:|---:|
| #N/A | Hold | **−2,146,826,031** | Hold | **−2,146,826,031** |
| #DIV/0! | Hold | **−2,146,826,066** | Hold | **−2,146,826,066** |
| 21.99 | 236.99 | 236.99 | 236.99 | 236.99 |

**Observed** — The two Value2 transfers turn error codes into ordinary negative charges. IFERROR then has no error to catch. The figures survive saving, opening and printing. All five formulas pass diff in each file.

**Expected** — The shared guide says an Excel error is a value that can be compared and written to a cell. The C# page describes DnaCalcError for a workbook cell. Readers moving to the object model need to know that Value2 represents errors as integers here. That read may be intentional for interop. Writing its result back as a price defeats the hold. Use the workbook indexer on both sides for these snapshots and check for DnaCalcError before releasing the bill.

**Reproduction** — 2/2 fresh projects with independent package installs. For comparison, install the wheel or npm package following the Python or JavaScript guide. Run [bill.py](cases/bill39/bill.py) with Python 3 or [bill.mjs](cases/bill39/bill.mjs) with Node beside the three C# outputs. In 2/2 fresh installs each, both languages preserved the errors through Value2 and produced Hold in all four columns. Checked all 18 files against saved XML, full recalculation, PDF and 90 formula matches.

## Changing only the read can turn the same missing price into a plausible charge of 42

1. Repeat step 1 with [Transfer.cs](cases/bill39/Transfer.cs) as Program.cs beside the three original outputs. Run `dotnet run`.
2. The program reads the missing price from the workbook indexer as DnaCalcError and writes it through Value2 to B3. It repeats the transfer with all three charges together in D. Run `dnacalc text transfer-missing.xlsx`.

**Observed** — [Both copies](cases/bill39/transfer-missing.xlsx) now price the missing item at **42**. The two bills print **257**. Division by zero becomes 7 with a total of 222. The available milk still costs 21.99. These are the numeric values of the C# error enum members. Only using the workbook indexer for the write too kept Hold here.

**Reproduction** — 2/2 independent projects with all three inputs each. All six additional prints agreed with the saved bills and all 30 formula comparisons passed.
