# Filling three charges through Value2 bills the first quantity three times

**Wrong data — a 600 shortfall if the reader expects relative references to follow each row.** Documentation gap, Excel behaviour unverified. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `ad16559e5643925bab657f9d831cab684c4ffb35`.

1. Install a release package as in `docs/guide/libraries/python.md`, `javascript.md` or `csharp.md` in a fresh folder. Run [charges14.py](cases/charges/charges14.py) with `python3 charges14.py` or [charges14.mjs](cases/charges/charges14.mjs) with `node charges14.mjs`. For C# use [Charges14.cs](cases/charges/Charges14.cs) as Program.cs in a new .NET 10 console project with DnaCalc.Excel 0.3.1 and run `dotnet run`.
2. The scripts use the guides’ application and Range pattern. Put quantities 1, 4 and 6 in A2:A4. Assign the single string `=$A2*75` to B2:B4 through Value2, C2:C4 through Formula and D2:D4 through Formula2. Sum each column.
3. Save, reopen and calculate in full. Compare the bottom references with `dnacalc text py-charges.xlsx` and run `dnacalc diff py-charges.xlsx` on the [output](cases/charges/py-charges.xlsx). Substitute the js or cs prefix for the other languages.

| Property | Three charges | Last formula | Total |
|---|---|---|---:|
| Value2 | 75, 75, 75 | `=$A2*75` | 225 |
| Formula | 75, 300, 450 | `=$A4*75` | 825 |
| Formula2 | 75, 300, 450 | `=$A4*75` | 825 |

**Observed** — All nine cells become formulas and all twelve saved calculations match. Only Value2 repeats the first reference verbatim. This differs from [a direct workbook assignment](one-renewal.md), where just one cell changes.

**Expected** — Billing eleven units at 75 should give 825. The shared setting and entering rules leave out how the object model fills a range with a formula. Explain that Value2 repeats the literal reference in this case. Use Formula or Formula2 for a relative fill and verify the last row. I’m unsure whether the Value2 distinction matches Excel and have [recorded the question](excel-questions.md).

**Reproduction** — 2/2 independent folders per language in Python, Node and C#, including fresh engines for full recalculation. All six runs gave the same three totals.
