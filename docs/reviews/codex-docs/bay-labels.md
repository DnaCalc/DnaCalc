# A formula for Bay 2 sends Bay 1’s 30 pallets to Bay 3 on the chart

**High for dispatch.** A report made from the chart assigns only eight pallets to Bay 1. The table on the same printout shows 30. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8c5e88cbc7b4ae23379049e4aad89fad3f7c1188`. [Excel behaviour is unverified](excel-questions.md).

1. In a fresh folder put the released CLI on PATH. Install the wheel as in `docs/guide/libraries/python.md` and run `python3 bays.py` with [bays.py](cases/bay75/bays.py). It puts three text labels in A and the pallet counts in B, then calls Chart.SetSourceData on A1:B4 by columns. In [before.xlsx](cases/bay75/before.xlsx) it builds the chart before replacing the middle label with `="2"`. In [after.xlsx](cases/bay75/after.xlsx) it builds the chart after that change and a full calculation.
2. Run `dnacalc get after.xlsx A3 C2` and `dnacalc diff after.xlsx` as in section 2 of `docs/guide/LINUX.md`. A3 contains text and C2 gives 30 for Bay 1. Both formulas match. In Bash run `diff <(dnacalc text before.xlsx) <(dnacalc text after.xlsx)`. The listings match too.
3. Run `dnacalc print after.xlsx --out after.pdf` and `dnacalc print before.xlsx --out before.pdf`. Read the labels under the tallest bars.
4. The script reopens each file, pairs the Pallets series’ XValues with its Values and totals the resulting list by bay. Compare `dnacalc get list-before.xlsx C2` with `dnacalc get list-after.xlsx C2`. The [second list](cases/bay75/list-after.xlsx) gives eight. Its SUMIF also passes diff.

| Chart made after entering the formula | Chart made before entering the formula |
|---|---|
| ![The 30 pallets appear above 3, with Bay 1 listed as 30 above the chart.](cases/bay75/after.png) | ![The 30 pallets appear above 1, agreeing with the table.](cases/bay75/before.png) |

**Observed** — Only the chart XML differs between the two files. With the formula already present, the chart treats Bay as another series. The Pallets series loses its category range and gets positions 1, 2, 3. Its quantities stay 8, 12, 30. The label that came from a formula is the only one that still looks right.

**Expected** — The object model description in `docs/architecture/OBJECT_MODEL.md` says SetSourceData takes a text first column as categories. All three labels are text. Readers of the library guides need to know that even one calculated label can change this choice. Check the series count and category range. Keeping just Pallets and setting XValues to A2:A4 explicitly, as in the chart-button sample’s use of XValues, kept all three assignments correct.

**Reproduction** — 2/2 fresh folders in Python, Node and C#. Checked 24 PDFs and 38 formula matches. To repeat the latter two languages, put [literal.xlsx](cases/bay75/literal.xlsx) beside [bays.mjs](cases/bay75/bays.mjs) or [Bays.cs](cases/bay75/Bays.cs). Install the local npm archive as in javascript.md and run `node bays.mjs`. For C# use the file as Program.cs in a new .NET 10 console project with the two local packages as in csharp.md and run `dotnet run`. Both recreate the chart and print 3,2,1 before and 1,2,3 after.

**Extent** — Run `python3 check.py` with [check.py](cases/bay75/check.py) beside bays.py. In each of two runs, all 42 arrangements containing at least one formula produced two series. In seven, the bays already ran from 1 to 3. The other 35 had at least two counts under the wrong bay. All six literal cases worked. Charting first and assigning categories explicitly each worked in all 48 trials.
