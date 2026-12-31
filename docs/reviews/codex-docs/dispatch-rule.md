# Removing two stock labels deletes the dispatch warning and prints SHIP 10 with six in stock

**Data loss.** A script deletes two whole rules on separate columns. The saved workbook loses a third rule on a column the script never asks to change. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`.

1. In a fresh folder install the wheel as in `docs/guide/libraries/python.md`. Run [stock.py](cases/stock73/stock.py) with Python 3. It creates [order.xlsx](cases/stock73/order.xlsx) with three rules. Large marks orders of five or more in B. Low marks stock below seven in C. WAIT replaces the shipping instruction in D when the order exceeds stock.
2. In the kept trial, open order.xlsx and get the first FormatCondition from each of B2:B4 and C2:C4. Keep both objects. Confirm their tests are `=B2>=5` and `=C2<7`. Call Delete on Large, then on Low. Calculate fully and save.
3. With the released CLI on PATH, run `dnacalc print py-kept.xlsx --out kept.pdf`, `dnacalc get py-kept.xlsx B2 C2 D2 E2` and `dnacalc diff py-kept.xlsx`. Compare with `dnacalc print py-again.xlsx --out again.pdf`. In that trial the script gets Low again from C after deleting Large.
4. Compare the reverse trial, which deletes Low first. In the inspect trial read the second object's AppliesTo and Formula1 immediately after deleting Large.

| [Keep both objects](cases/stock73/py-kept.xlsx) | [Get Low again](cases/stock73/py-again.xlsx) |
|---|---|
| ![Low remains on six units and Dispatch says SHIP 10](cases/stock73/kept.png) | ![Both stock labels are gone and Dispatch says WAIT](cases/stock73/again.png) |

**Observed** — Both deletes succeed. The second object now reports `$D$2:$D$4` and `=D2>C2`. Deleting through it erases WAIT. Only Low remains in the saved worksheet. Tea still has −4 left and all six formulas pass diff. Reopening and recalculating keeps SHIP 10. Getting Low again or reversing the two deletes leaves just WAIT, as intended.

**Expected** — Deleting the rule on B should leave the object for C pointing to C or invalidate it. It should never silently delete a rule from D. The object model sections of the library guides should tell readers to get each rule again from its own range after a deletion. These are separate, complete rules. No part of a shared rule was removed. The [Excel comparison](excel-questions.md) is open.

**Reproduce in the other libraries** — Start each in a fresh folder with order.xlsx. Follow javascript.md to install the npm archive and run [stock.mjs](cases/stock73/stock.mjs) with Node. For C# add DnaCalc.Excel in a new .NET 10 console project using the two local packages, use [Stock.cs](cases/stock73/Stock.cs) as Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands, place [stock.c](cases/stock73/stock.c) and the workbook there and run `cc stock.c $(pkg-config --cflags --libs dnacalc) -o stock && ./stock`.

**Reproduction** — 2/2 fresh folders per language. All four saved identical files for each of the three deletion orders or lookup methods. Checked 28 PDFs, the surviving rules, reopened formats and 168 formula matches.

**Order matters** — Run [orders.py](cases/stock73/orders.py) beside order.xlsx. It tries all six creation orders and both deletion orders. In each of two runs, keeping the second object lost WAIT in two of twelve cases, raised error 1004 in four and worked in six. Getting the second object again preserved WAIT and removed both labels in all twelve.
