# The preview quotes 30 for an order the worksheet prices at 180

**High for quotes made before creating a workbook.** Documentation gap in `docs/guide/libraries/README.md` and the Python, JavaScript and C# walkthroughs at `727c33869171a7d238b0bc2cc313a6e38e618a57`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder install the released wheel as in the Python guide and run [units.py](cases/units21/units.py) with Python 3. For Node install the released npm archive and run [units.mjs](cases/units21/units.mjs). For C# use [Units.cs](cases/units21/Units.cs) as Program.cs in a new .NET 10 console project with DnaCalc.Excel from the two local packages and run `dotnet run`.
2. Start with the guide’s `=SUM(A1:A3)*B1`, quantities 1, 2, 3 and price 10. The example gives 60. Use the same data and expression in a workbook, putting the total in B2.
3. Change the last quantity to three packs of five. Assign the single string `=3*5` to A3 in each, for example `total["A3"] = "=3*5"` and `book["A3"] = "=3*5"`. Compare the answers. The scripts store the preview in B3 before saving. Repeat the calculation with 15 in A3.
4. Inspect [the file](cases/units21/py-units.xlsx) with `dnacalc text py-units.xlsx` and `dnacalc diff py-units.xlsx` from linux-v0.3.0 at `f1f21a8a`.

**Observed** — The standalone formula reports no problems and gives **30**. Its A3 holds text, which SUM skips. In the workbook A3 calculates 15, so B2 gives **180**. Both formulas pass diff. The quote in B3 stays at 30 on reopening. With the number 15 both routes give 180.

**Expected** — The shared guide says a string beginning with an equals sign becomes a formula when set outside a list. A reader following that rule would include all 18 units in both totals. The standalone formula accepts values for its surrounding cells and keeps the expression as text. This may be intentional. The guides should explain that limit at the example and tell readers to pass the calculated quantity or use a workbook for linked calculations.

**Reproduction** — 2/2 fresh installations and processes per language. All six saved files were byte-identical. No Text formatting, object model calls or single-cell range transfers were involved.
