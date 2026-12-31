# A refused chart change still hides West’s 900 target behind 420 in sales

**High.** A script can catch the error, save the day's sales and unknowingly send out a comparison on two different scales. The numbers in the table are correct. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`.

1. In a fresh folder install the local wheel following `docs/guide/libraries/python.md`. Run [sales.py](cases/axis76/sales.py) with Python 3. It creates [sales.xlsx](cases/axis76/sales.xlsx) with two series of columns, Target and Sales, on one scale.
2. The script reopens that file in a fresh engine and corrects West’s sales in C4 from 400 to 420. In the axis run it tries `sales.AxisGroup = 2` on the second series and catches ExcelError. In the keep run it makes only the cell correction. Both runs calculate fully, save a copy, reopen and read the series again.
3. Run `dnacalc get py-axis.xlsx B5 C5`, `dnacalc diff py-axis.xlsx`, `dnacalc print py-axis.xlsx --out axis.png` and `dnacalc print py-keep.xlsx --out keep.png`. Compare West in the two prints.

| [After “Object required (424)”](cases/axis76/py-axis.xlsx) | [Cell correction alone](cases/axis76/py-keep.xlsx) |
|---|---|
| ![West's orange column reaches 420 on a new right scale and completely covers the target.](cases/axis76/axis.png) | ![On a single scale, West's 420 is below half its 900 target.](cases/axis76/keep.png) |

**Observed** — Despite the exception, Sales immediately reports axis 2 and keeps it after reopening. The saved chart uses a second pair of axis IDs. The right scale goes to 450 and the left to 1,400. Both formulas pass diff, with 920 in sales against 3,100. Setting ChartType to 4 instead raises the same error and leaves Sales as a line. An invalid axis of 3 raises error 1004 and leaves a file identical to the cell correction alone. The same axis change on a newly created chart succeeds without an error.

**Expected** — Under “What to know in every language” the [shared guide](https://github.com/DnaCalc/DnaCalc/blob/8c5e88cbc7b4ae23379049e4aad89fad3f7c1188/docs/guide/libraries/README.md) says an exception or C error status means DNA Calc refused the call. If the change takes effect, the call should report success. Readers need to know that after this error they must check the series or reopen the original and reapply just the intended cell edits before saving.

**Other languages** — Start with sales.xlsx in a fresh folder for each. Follow javascript.md to install the local package and run [sales.mjs](cases/axis76/sales.mjs) with Node. For C# add DnaCalc.Excel from the two local packages to a new .NET 10 console project as in csharp.md, copy [Sales.cs](cases/axis76/Sales.cs) to Program.cs and run `dotnet run`. For C follow c.md through exporting the paths. Put sales.xlsx and [sales.c](cases/axis76/sales.c) in the unpacked folder and run `cc sales.c $(pkg-config --cflags --libs dnacalc) -o sales && ./sales`.

**Reproduction** — 2/2 fresh folders per language. Node and C# also threw, C returned status 2 with the same message. All four saved identical bytes per route. Checked the chart XML, reopened values, 34 PDFs and 68 formula matches. In each of two [64-trial sweeps](cases/axis76/sweep.py) beside sales.py, all 16 changes to a reopened chart raised 424 and stuck. All 16 on new charts succeeded. This held for either series, columns and lines, with and without labels. The 32 unchanged or invalid assignments kept their original settings.
