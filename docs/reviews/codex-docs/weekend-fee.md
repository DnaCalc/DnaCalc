# A Friday invoice falls due on Sunday and an on-time payment incurs a fee of 75

**High for billing scripts.** A gap in the library guides at `1f58442364ba29018e67f290ee02708e8a335cf1`. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. The engine and workbook have independent calendars. This appears intentional.

1. In a fresh folder install the released wheel as in `docs/guide/libraries/python.md`. Run [weekday.py](cases/days36/weekday.py) with Python 3. It makes a [standard invoice](cases/days36/bill-1900.xlsx) and a [1904 invoice](cases/days36/bill-1904.xlsx). Both use DATE for Friday 8 January 2027 and for payment on Monday 11 January.
2. Open both files in one standard engine. Each bill allows one working day. Read A2 as a number. Put `engine.WORKDAY(day,1)` in B2 and `book.application.WorksheetFunction.call("WorkDay",day,1)` in C2. D2 contains `=WORKDAY(A2,1)`. Row 3 charges 75 if payment is later than the date above it. Repeat with a 1904 engine.
3. Run `dnacalc diff py-1900-1904.xlsx` and `dnacalc print py-1900-1904.xlsx --out bill.pdf` using linux-v0.3.0. Check Direct, Via book and Formula on the first page and Paid on the second.
4. For Node put the two original invoices beside [weekday.mjs](cases/days36/weekday.mjs), install the released package as in `javascript.md` and run `node weekday.mjs`. For C# use a new .NET 10 console project with DnaCalc.Excel from the two released packages as in `csharp.md`. Put both originals in the project and use [Weekday.cs](cases/days36/Weekday.cs) as Program.cs. Run `dotnet run`. The C# test uses the default engine only.

| Engine | Invoice | Direct due date | Direct fee | Via book and formula |
|---|---|---|---:|---|
| Standard | Standard | Mon 11 Jan | 0 | Mon 11 Jan, 0 |
| Standard | [1904](cases/days36/py-1900-1904.xlsx) | **Sun 10 Jan** | **75** | Mon 11 Jan, 0 |
| 1904 | [Standard](cases/days36/py-1904-1900.xlsx) | **Sat 9 Jan** | **75** | Mon 11 Jan, 0 |
| 1904 | 1904 | Mon 11 Jan | 0 | Mon 11 Jan, 0 |

**Observed** — On the 1904 invoice the default engine takes 44933 and returns 44935. The workbook takes 44933 and returns 44936. The scripts write both answers as numbers. All six formulas match on recalculation, including the fee on the weekend deadline. No native date conversion, system clock, holiday list or change to an existing workbook’s calendar is involved.

**Expected** — The next working day is Monday in either file. The shared guide describes dates as day counts. The C header `dnacalc_functions.h` mentions that a workbook has its own setting. The language guides should explain that reading a number from an open workbook and feeding it straight to a function on the same engine can change which days count as weekends. For files with different calendars, the workbook’s WorksheetFunction or a worksheet formula kept the correct deadline in both.

**Reproduction** — 2/2 fresh installations and processes in each language. Checked 20 saved files, 40 printed pages and 120 formula results. I also ran [year.py](cases/days36/year.py) beside both invoices twice. With the default engine on the 1904 file, 157 of the 365 starting dates in 2027 gave weekend deadlines. Of those, 105 fell before the next working day. The workbook method matched an independent Monday to Friday calendar on all 365 dates in each of the four combinations.
