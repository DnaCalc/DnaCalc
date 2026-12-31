# Removing branch subtotals puts tomorrow’s milk on today’s invoice

**High.** An order hidden before grouping becomes visible and adds 450 to the amount due. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh folder put the released CLI on PATH. Run `dnacalc skin catalogue --json` and find `classic.subtotal`. It describes adding summary rows at each change of group and taking them out again. Install the released wheel as in `docs/guide/libraries/python.md`. Run [delivery.py](cases/round86/delivery.py) with Python 3.
2. Print [orders.xlsx](cases/round86/orders.xlsx) with `dnacalc print orders.xlsx --out today.pdf`. Row 3 with tomorrow’s delivery was hidden manually before the first save. C7 uses `=SUBTOTAL(109,C2:C5)` to total visible deliveries. Today’s bread, sugar and oil cost 1,050.
3. The script uses the object model to subtotal A1:C5 by Branch, summing Charge. Check [grouped.xlsx](cases/round86/grouped.xlsx) with `dnacalc get grouped.xlsx C8 C10`. The new Grand Total includes all 1,500. Due today still correctly shows 1,050.
4. Remove the three summaries with RemoveSubtotal on A1:C8. Run `dnacalc get py-remove.xlsx C3 C7 --json`, `dnacalc diff py-remove.xlsx` and `dnacalc print py-remove.xlsx --out after.pdf`. Compare with py-only.xlsx, which runs RemoveSubtotal on the original A1:C5 without grouping first.

| [Original](cases/round86/orders.xlsx) | [After adding and removing subtotals](cases/round86/py-remove.xlsx) |
|---|---|
| ![Today’s visible deliveries total 1050](cases/round86/orders-crop.png) | ![Milk tomorrow appears and the bill rises to 1500](cases/round86/py-remove-crop.png) |

**Observed** — All four original amounts and the formula in C7 are unchanged. Row 3 has lost its hidden flag and Due today now prints **1,500**. Diff matches the new total. The extra hidden row outside the list stays hidden. Removal alone preserves 1,050 and the original print. Reopening between operations or placing summaries above the groups still gives 1,500. Simply [repeating Subtotal](cases/round86/py-repeat.xlsx) with replacement on the grouped list also makes the milk visible. With an active filter the command stops and asks to clear it.

**Expected** — Removing the summaries should preserve a delivery already hidden before grouping, or the instructions should tell readers that the operation can show such rows and change totals. The library and catalogue should distinguish manual hiding from filtering here. Check which orders are visible after removing or replacing subtotals before sending a bill. [Excel behaviour is unchecked](excel-questions.md). No original order row contains a SUBTOTAL formula.

**Other languages** — Use orders.xlsx in fresh directories. Follow javascript.md and run [delivery.mjs](cases/round86/delivery.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, put [Delivery.cs](cases/round86/Delivery.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and environment steps, put orders.xlsx and [delivery.c](cases/round86/delivery.c) there and run `cc delivery.c $(pkg-config --cflags --libs dnacalc) -o delivery && ./delivery`.

**Reproduction** — 2/2 fresh installations per language. The four add-and-remove runs wrote identical files in each trial. Python also ran the controls. Checked row flags in the worksheet XML, full recalculation after reopening, 20 PDFs and 32 formula matches.
