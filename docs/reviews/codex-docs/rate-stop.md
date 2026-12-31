# A loan passes the monthly limit because the rate series leaves out 11.50%

**High for comparing loan offers.** The highest payment in the series is 2,623.14. At the requested last rate the payment is 2,666.07, above the limit of 2,650. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh directory put the release CLI on PATH. Install the wheel as in `docs/guide/libraries/python.md`. Run [budget.py](cases/stress88/budget.py) with Python 3. It repeats the guide’s PMT calculation for 250,000 over 240 months. The guide’s two payments of 2,289.67 and 2,666.07 agree. In [loan.xlsx](cases/stress88/loan.xlsx), A9 starts a list of trial rates at 9.25%. B3 gives the upper rate of 11.50%.
2. Run [rates.py](cases/stress88/rates.py). It starts fresh each time. On A9:A18 call DataSeries down the column with a linear step of 0.0025 and a stop of 0.115. The script also tries the same ten rows without the stop and with stops one basis point below and above 11.50%.
3. Run `dnacalc get py-stop.xlsx B3 B4 A17 A18 B20 B21 B22 --json`, `dnacalc diff py-stop.xlsx` and `dnacalc print py-stop.xlsx --out stop.pdf`. Repeat with py-length.xlsx, changing the output name.

| [Stop at 11.50%](cases/stress88/py-stop.xlsx) | [Same range without a stop](cases/stress88/py-length.xlsx) |
|---|---|
| ![Nine rates, highest payment 2623.14 within the limit](cases/stress88/py-stop-crop.png) | ![Ten rates, highest payment 2666.07 exceeds the limit](cases/stress88/py-length-crop.png) |

**Observed** — The call succeeds with A18 blank. The print is identical to stopping at 11.49%. Specifying 11.51% or omitting the stop fills A18. Its value then reads back as 0.11500000000000002, slightly above 0.115. The two decisions survive reopening and all 14 formulas match in each workbook.

**Expected** — Nine increases of 0.25 percentage points take 9.25% to 11.50%. A reader using the object model and the catalogue’s Series command to try the range between the guide’s two rates needs a warning that a decimal stop can omit the last payment. Check the count and the final rate. Using the known row count worked here. In [limits.py](cases/stress88/limits.py), 460 of 700 decimal lists fell one row short. Filling the same series as whole basis points included the last value in all 700. [Whether Excel also omits it is open](excel-questions.md).

**Reproduction** — 2/2 fresh setups per language. Four libraries wrote identical files for each stop choice. Checked 34 PDFs and 476 formula matches. Independent decimal arithmetic agreed with the payments for every rate actually present.

**Other languages** — Copy loan.xlsx into each fresh folder. Install the local npm archive as in javascript.md and run [rates.mjs](cases/stress88/rates.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, use [Rates.cs](cases/stress88/Rates.cs) as Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put loan.xlsx and [rates.c](cases/stress88/rates.c) there and run `cc rates.c $(pkg-config --cflags --libs dnacalc) -o rates && ./rates`.
