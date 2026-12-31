# Filling daily deadlines charges 225 in late fees for three payments made six hours early

**High for recurring payments.** A daily cutoff of 18:00 becomes midnight. Whether automatic fill keeps the cutoff depends on the display format. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh directory put the released CLI on PATH. Install the local wheel as in `docs/guide/libraries/python.md`. Run [fees.py](cases/due88/fees.py) with Python 3. It enters 7 Dec 2026 18:00 into A2 and records four payments at noon on 7–10 December. The fee is 75 when the receipt is later than the deadline. The first column in [due.xlsx](cases/due88/due.xlsx) shows the date with the common cutoff in the heading. [time.xlsx](cases/due88/time.xlsx) also shows the time in each row.
2. Run [daily.py](cases/due88/daily.py). For each input it starts fresh and fills A2:A5 from A2 with AutoFill using Default, Fill Series or Fill Days. A fourth run uses DataSeries with a step of one day.
3. Run `dnacalc get py-due-auto.xlsx A2 A3 A4 A5 C7 --json`, `dnacalc diff py-due-auto.xlsx` and `dnacalc print py-due-auto.xlsx --out first.pdf`. Compare with py-time-auto.xlsx and py-time-days.xlsx using different output names.

![Automatic fill with dates only prints 225 due on four noon payments](cases/due88/py-due-auto-crop.png)

| Method | Date shown | Date and time shown |
|---|---:|---:|
| Default AutoFill | [225](cases/due88/py-due-auto.xlsx) | [0](cases/due88/py-time-auto.xlsx) |
| AutoFill with Fill Series | 225 | 0 |
| AutoFill with Fill Days | 225 | [225](cases/due88/py-time-days.xlsx) |
| DataSeries with Day | [0](cases/due88/py-due-linear.xlsx) | 0 |

**Observed** — Both inputs store 46363.75 in A2. In the first column of results, automatic fill writes 46364, 46365 and 46366. Showing the time before automatic fill keeps the .75 on all three. Choosing Fill Days explicitly drops it even with the time visible. The five formulas pass diff throughout.

![Fill Days leaves midnight on the three new days](cases/due88/py-time-days-crop.png)

![Default fill with the time visible retains all four 18:00 deadlines](cases/due88/py-time-auto-crop.png)

**Expected** — The catalogue’s `grid.fill-handle-days` describes continuing dates day by day. The shared library guide describes dates as day counts. Adding one day to 46363.75 gives 46364.75. The library instructions should flag that filling can discard a time even when the cell displays it. For daily deadlines here, `Range("A2:A5").DataSeries` with columns, chronological, day and step 1 kept the full interval with either format. [Excel behaviour is unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh setups per language. Each produced the same eight files apart from filenames. Checked 68 PDFs and 340 formula matches. In each run of [sweep.py](cases/due88/sweep.py), all 448 new deadlines from non-midnight starts lost the time with automatic fill and date alone. All 448 kept it with the time visible. Fill Days lost all 896. Tested both directions, four regions and both workbook date systems.

**Other languages** — Put due.xlsx and time.xlsx in each new directory. Install the local npm archive as in javascript.md and run [daily.mjs](cases/due88/daily.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the local packages as in csharp.md, use [Daily.cs](cases/due88/Daily.cs) as Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put the two files and [daily.c](cases/due88/daily.c) there and run `cc daily.c $(pkg-config --cflags --libs dnacalc) -o daily && ./daily`.
