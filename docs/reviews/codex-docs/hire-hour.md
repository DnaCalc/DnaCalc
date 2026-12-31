# Showing the saved 10:00 finish adds an hour to a three-hour hire

**High for billing.** A charge of 450 becomes 600 with no change to the printed start, finish or duration. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8ad006db4c1c975e88b0a440b8aeada693919ee8`.

1. In an empty folder install the released wheel as in `docs/guide/libraries/python.md`. Run [hire.py](cases/hire77/hire.py) with Python 3. It enters 24 Dec 2026 07:00 and 10:00 in B2 and B3. Each hour started costs 150. B4 calculates `=(B3-B2)*24`, B5 bills `=ROUNDUP(B4,0)` hours, and B7 gives 450.
2. Save the current finish as a scenario with `sheet.Scenarios.call("Add", "Morning", sheet.get("Range", "B3"))`. Save [hire.xlsx](cases/hire77/hire.xlsx). In a fresh engine open that file, call `sheet.get("Scenarios", "Morning").call("Show")`, calculate fully and save [py.xlsx](cases/hire77/py.xlsx). No intervening edit is needed.
3. Run `dnacalc get py.xlsx B3 B4 B5 B7 B8`, `dnacalc diff py.xlsx` and `dnacalc print py.xlsx --out shown.pdf`. Compare with hire.xlsx, then typed.xlsx where the script enters 10:00 again.
4. Open `xl/worksheets/sheet1.xml` inside hire.xlsx. Compare the value of B3 with the inputCells value for B3 in Morning.

| [Before Show](cases/hire77/hire.xlsx) | [After Show](cases/hire77/py.xlsx) |
|---|---|
| ![07:00 to 10:00 costs 450 for three hours](cases/hire77/hire.png) | ![07:00 to 10:00 costs 600 for four hours despite three hours displayed](cases/hire77/py.png) |

**Observed** — The sheet stores 46380.416666666664. The scenario already holds 46380.4166666667. Showing it puts the finish about three microseconds later. B4 rises from 3 to 3.000000000873115. Both files pass all four formula checks. Showing Morning immediately, even before saving, also costs 600. Reopening alone and entering the same finish again each give 450.

**Expected** — The What-if section in `docs/user/README.md` describes keeping a trial as an Excel scenario. The catalogue entries classic.save-scenario and classic.show-scenario describe saving the current values and putting them back. A reader using the library object model to repeat a quote needs to know that the saved input can lose precision. For hires measured to the second, B8 rounds the elapsed seconds before charging for each hour started. That check kept 450. Only the library and CLI results were checked. [Excel behaviour is open](excel-questions.md).

**Other languages** — Put hire.xlsx in each new working folder. Install the local archive as in javascript.md and run [hire.mjs](cases/hire77/hire.mjs) with Node. In a new .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, use [Hire.cs](cases/hire77/Hire.cs) as Program.cs and run `dotnet run`. For C follow c.md through unpacking and exporting the paths, put [hire.c](cases/hire77/hire.c) and hire.xlsx in the unpacked directory and run `cc hire.c $(pkg-config --cflags --libs dnacalc) -o hire && ./hire`.

**Reproduction** — 2/2 fresh directories per language. All four saved identical files after Show. Checked 18 PDFs, the stored and reopened values and 72 matching formulas. In each run of [sweep.py](cases/hire77/sweep.py) beside hire.py, saving only the finish added an hour to 7 of 21 three-hour hires with dates and 7 of 21 without dates. Saving both times together reduced those counts to 0 and 1. All 84 hires with a genuine one-minute overrun still cost 600 with the whole-second check.
