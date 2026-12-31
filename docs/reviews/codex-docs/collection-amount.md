# A collection script takes 225 from a recalculated invoice that prints 75 due

**High for billing.** Documentation gap in the Linux add-in and library guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. I have not established whether Excel recalculates this name on F9.

1. In a fresh folder put [visible.xlsx](cases/mark50/visible.xlsx) and [flag.xlsx](cases/mark50/flag.xlsx). In the first workbook delivery costs 75 and assembly 150. C3 drops assembly when B3 is crossed out. The local name Cancelled reads the strikethrough with `=GET.CELL(23,$B$3)`. The second workbook reads a TRUE/FALSE flag instead.
2. Install the release wheel as in `docs/guide/libraries/python.md`. Run [update.py](cases/cancel50/update.py) with Python 3. To repeat with JavaScript, install the local npm archive and run [update.mjs](cases/cancel50/update.mjs) with Node. For C# create a .NET 10 console project, add DnaCalc.Excel from the two local packages, use [Collect.cs](cases/cancel50/Collect.cs) as Program.cs and run `dotnet run`.
3. Each test starts with 225 due, then cancels assembly through the guide's object model. It sets `Range("B3").Font.Strikethrough` to true or changes the flag in B6. After calculation it reads C4 and puts the amount to collect into B7 as a number.
4. With linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, run `dnacalc get py-visible-application.xlsx C3 C4 B7 --json`, `dnacalc diff py-visible-application.xlsx` and `dnacalc print py-visible-application.xlsx --out bill.pdf`. Compare with py-visible-full.xlsx.

| Calculation before reading C4 | Stored due | Printed due | To collect |
|---|---:|---:|---:|
| [Application.Calculate](cases/cancel50/py-visible-application.xlsx) | 225 | 75 | **225** |
| Workbook calculation, full set to false | 225 | 75 | **225** |
| [Full workbook calculation](cases/cancel50/py-visible-full.xlsx) | 75 | 75 | 75 |
| Application.CalculateFull | 75 | 75 | 75 |
| Flag in B6, all four methods | 75 | 75 | 75 |

**Observed** — The crossed-out item remains in the amount read by the script even after ordinary calculation. Diff flags C3 and C4. Recalculating for print corrects both formulas but leaves the copied amount of 225 in B7. All three languages give the same results. No terminal editor or loaded add-in is involved.

**Expected** — “The information functions” in `docs/architecture/LINUX_ADDINS.md` describes using these functions in names and recalculating after changing a colour. The shared library guide says a read calculates what it needs. Readers applying that advice to a formatting change need to know that ordinary calculation can leave a name reading the previous format. Request a full calculation before exporting the amount or store the decision as a cell value. Whether this is intentional is [open](excel-questions.md).

**Reproduction** — 2/2 fresh sets per language, each with a new engine per calculation method. Verified 48 workbooks, including the saved strikethrough, and all 48 printed pages.
