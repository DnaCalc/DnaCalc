# C# fills in a missing day with zero and releases an incomplete invoice

**High for billing.** Linux x64, .NET 10, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Library guides at `56909d80981e241045f79a959738f1271cc5b022`.

1. In a fresh folder make a .NET 10 console project. Add DnaCalc.Excel as in `docs/guide/libraries/csharp.md`, with both released NuGet packages together in the local package folder. Use [Days.cs](cases/days40/Days.cs) as Program.cs and run `dotnet run`.
2. Monday and Wednesday cost 180 and 240. Leave Tuesday’s cell B3 untouched. Read B2:B4 through the application’s Range.Value2. Check that the middle element is null. Compare WorksheetFunction.Average on the range and on the returned array with engine.AVERAGE on that array.
3. Assign that one array unchanged to C2:C4 through Value2 and D2:D4 through the workbook indexer. In E copy one day at a time. The program counts numeric entries and holds the invoice until all three days have an amount.
4. Run `dnacalc text missing.xlsx`, `dnacalc diff missing.xlsx` and `dnacalc print missing.xlsx --out missing.pdf` with linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Compare [missing.xlsx](cases/days40/missing.xlsx) with [a waived Tuesday](cases/days40/waived.xlsx) and [a charge of 150](cases/days40/received.xlsx).

| Missing Tuesday | Tuesday on disk | Days counted | Daily average | Printed invoice |
|---|---|---:|---:|---:|
| Original | Blank | 2 | 210 | Hold |
| Value2 array | **0** | **3** | **140** | **420** |
| Workbook indexer | Blank | 2 | 210 | Hold |
| Individual writes with ClearContents for null | Blank | 2 | 210 | Hold |

**Observed** — WorksheetFunction.Average already gives 140 for the array before any copy. It gives 210 for the Range, as does engine.AVERAGE for the array. Assigning a single null through Value2 throws NullReferenceException. The script catches it and clears E3 explicitly. The block write succeeds silently. A genuine zero gives 420 across all four columns and a charge of 150 gives 570.

**Expected** — An unreported day should stay distinct from a waived day. The shared library README describes setting as storing the supplied values and the C# guide describes empty cells as DnaCalcEmpty. The object model section should explain that Value2 reads a blank as null and that passing this array back through the C# object model can turn the blank into zero. Use the workbook indexer for this transfer and calculate the mean on the original range or with engine.AVERAGE.

**Reproduction** — 2/2 fresh C# projects. In separate fresh folders install the wheel or npm package as in the corresponding guide and put the three C# files ending in .xlsx beside [days.py](cases/days40/days.py) or [days.mjs](cases/days40/days.mjs). Run with Python 3 or Node. In 2/2 installs per language both kept Tuesday blank and printed Hold in every column. Across all 18 files, saved cells, full recalculation and PDF agreed. All 216 formulas passed diff.

**C comparison** — Follow the unpack, directory and export commands in `docs/guide/libraries/c.md`. Put the three input workbooks above and [day.c](cases/days40/day.c) beside the unpacked examples folder. Run `cc day.c $(pkg-config --cflags --libs dnacalc) -o day && ./day`. The program checks the same Value2 read and write through dna_member, and copies both the workbook and Value2 reads through dna_set. The blank comes back as DNA_EMPTY and remains blank in all three copies. A second missing-day trial with `=NA()` keeps the error. All four columns show Hold for those two cases, 420 for zero and 570 for 150. Verified in 2/2 fresh extractions with eight PDFs and 98 matching formulas.
