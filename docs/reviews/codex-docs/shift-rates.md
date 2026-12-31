# Entering eight hours replaces all three pay rates with 8

**Data loss.** Friday’s payroll comes to 136 instead of 1,960. Both the row totals and a separate check using the named ranges agree on the lower amount. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`.

1. In an empty folder install the local wheel as in `docs/guide/libraries/python.md`. Run [shift.py](cases/wage74/shift.py) with Python 3. It makes [jobs.xlsx](cases/wage74/jobs.xlsx) with three workbook names in this order, LastWeek, HoursWorked and PayRate. Hours are in B2:B4 and rates in C2:C4.
2. Open the file in a fresh engine. Get HoursWorked by name through ActiveWorkbook.Names. Keep both that Name object and its RefersToRange. Delete just the obsolete LastWeek name. Check that HoursWorked still refers to B2:B4.
3. Insert a row at the top for the heading Friday. Using the original HoursWorked object, set `hours.RefersToRange.Value2 = 8`. Calculate fully and save. Run `dnacalc get py-held.xlsx B3 C3 D6 D8`, `dnacalc diff py-held.xlsx` and `dnacalc print py-held.xlsx --out held.pdf`.
4. Compare with py-again.xlsx, which gets HoursWorked by name again after inserting the row. Also compare py-range.xlsx, which writes to the Range kept in step 2.

| [Keep the Name](cases/wage74/py-held.xlsx) | [Get HoursWorked again](cases/wage74/py-again.xlsx) |
|---|---|
| ![Hours stay at 6, 4 and 7. All three rates become 8. Total and check both give 136.](cases/wage74/held.png) | ![Each job has 8 hours. Rates stay at 75, 90 and 80. Total and check both give 1960.](cases/wage74/again.png) |

**Observed** — After Insert, the original object calls itself PayRate and returns C3:C5. Its earlier Range still identifies B3:B5. Both definitions in the saved file are correct. The write replaced 75, 90 and 80 with 8. The hours stayed at 6, 4 and 7. All five formulas pass diff, including `=SUMPRODUCT(HoursWorked,PayRate)`. Omitting either LastWeek’s deletion or the row insertion preserves all three rates.

**Expected** — Deleting an unrelated name and making room for a heading should leave HoursWorked pointing to the hours, or cause a clear refusal. The library guides’ object model examples keep objects while editing a sheet. Readers need to know when to fetch a name again. Here either getting HoursWorked again or keeping the original Range gave 600 + 720 + 640. [Excel behaviour is unchecked](excel-questions.md).

**Other languages** — Put jobs.xlsx in each fresh folder. Follow javascript.md to install the package and run [shift.mjs](cases/wage74/shift.mjs) with Node. For C# add DnaCalc.Excel from the two local packages to a new .NET 10 console project as in csharp.md, put [Shift.cs](cases/wage74/Shift.cs) in Program.cs and run `dotnet run`. For C follow c.md through unpacking and exporting the paths. Put jobs.xlsx and [shift.c](cases/wage74/shift.c) in the unpacked directory and run `cc shift.c $(pkg-config --cflags --libs dnacalc) -o shift && ./shift`.

**Reproduction** — 2/2 fresh folders per language. All four saved identical bytes for each route. Verified 30 PDFs, the stored rates and names, reopened results and 150 formula matches. In two runs of [sweep.py](cases/wage74/sweep.py), each with 156 trials, even inserting an empty row at row 40 after deleting LastWeek changed the target. For both workbook and sheet names, one of six creation orders switched to PayRate, two refused the read and three kept HoursWorked. All six kept HoursWorked without the insertion.
