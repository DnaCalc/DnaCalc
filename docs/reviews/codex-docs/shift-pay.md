# Writing back an unchanged shift cuts eight hours of pay to seven

**High for payroll.** The sheet still shows eight hours and confirms the shift qualifies. The payment falls by 150. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `9dfabff335557760d2d969c2a675be985edb9504`.

1. In a fresh folder put the CLI on PATH and install the wheel as in `docs/guide/libraries/python.md`. Run [shift.py](cases/wage89/shift.py) with Python 3. It enters 08:00 and 16:00 in B2 and B3. B4 subtracts the times, B5 checks for at least eight hours, and B6 counts completed hours with `=INT(B4*24)`. Pay in B8 is 1,200 at 150 per hour.
2. Run [pay.py](cases/wage89/pay.py). Open [shift.xlsx](cases/wage89/shift.xlsx), take `target = book.application.get("Range", "B2:B4")` and assign `target.Formula2 = target.Formula2`. The returned block contains two numbers and the formula `=B3-B2`. Calculate fully and save.
3. Run `dnacalc get py-block.xlsx B2 B3 B4 B5 B6 B8 --json`, `dnacalc diff py-block.xlsx` and `dnacalc print py-block.xlsx --out pay.pdf`. Compare with the input. The script repeats the operation on B3 alone, on B4 alone and with Value2 on just the two times.

| Original | [After writing B2:B4 back](cases/wage89/py-block.xlsx) |
|---|---|
| ![Eight hours paid at 150](cases/wage89/shift-crop.png) | ![Eight hours shown, seven paid](cases/wage89/py-block-crop.png) |

**Observed** — Formula2 reads the finish as the number 0.6666666666666666 and stores 0.666666666666666. Writing only the finish also pays 1,050. Both times still print identically, B5 stays TRUE and all four formulas pass diff. Writing just the formula in B4 or using Value2 for B2:B3 keeps 1,200.

**Expected** — A script reading a mix of times and formulas and writing the same values back should preserve the paid hours. The shared guide distinguishes setting a value from entering text. The object model examples should warn that even a numeric result written back through Formula2 can lose digits. Leave the time cells out of formula updates. In [sweep.py](cases/wage89/sweep.py), 11 of 16 eight-hour shifts lost an hour in each of four regions. Value2 preserved all 32 time entries in each region. For shifts recorded to the second, rounding elapsed seconds before counting whole hours also kept all 16 correct. [Excel behaviour is unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh installations per language. All four wrote byte-identical files for each operation. Verified the saved numbers, full recalculation, 34 PDFs and 136 formula matches.

**Other languages** — Copy shift.xlsx to each fresh folder. Install the npm archive as in javascript.md and run [pay.mjs](cases/wage89/pay.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the local packages as in csharp.md and use [Pay.cs](cases/wage89/Pay.cs) as Program.cs with `dotnet run`. For C follow c.md through the directory and export commands. Put [pay.c](cases/wage89/pay.c) and shift.xlsx there and run `cc pay.c $(pkg-config --cflags --libs dnacalc) -o pay && ./pay`.
