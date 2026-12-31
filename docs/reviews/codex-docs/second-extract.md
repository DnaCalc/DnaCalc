# Repeating the same copy for East puts West’s 800 on East’s bill

**High.** The guide omits how the first copy changes what a destination address means on the next run. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh directory install the local wheel as in `docs/guide/libraries/python.md` and put the released CLI on PATH. Place [orders.xlsx](cases/copy87/orders.xlsx) beside [extract.py](cases/copy87/extract.py) and run `python3 extract.py`. Each case starts with the original file. Follow the case labelled `twice`.
2. Use AdvancedFilter in copy mode on A9:C13 with D1:D2 selecting West and empty F1 as the destination. Inspect [the first result](cases/copy87/py-west.xlsx) with `dnacalc get py-west.xlsx F2 G2 H2 F3 G3 H3 E13`. West ordered Tea and Milk for 100 and 700.
3. Repeat with D4:D5 selecting East and the same destination F1. Run `dnacalc get py-twice.xlsx F2 G2 H2 F3 G3 H3 E13`, `dnacalc diff py-twice.xlsx` and `dnacalc print py-twice.xlsx --out east.pdf`.
4. Repeat the checks on py-headers.xlsx with a new output name. The second call names all three headings F1:H1. Also compare [copying East first](cases/copy87/py-beside.xlsx) to empty F1.

| [F1 both times](cases/copy87/py-twice.xlsx) | [F1 then F1:H1](cases/copy87/py-headers.xlsx) |
|---|---|
| ![East listed against Tea and Milk for 800](cases/copy87/py-twice-crop.png) | ![East listed against Coffee and Bread for 500](cases/copy87/py-headers-crop.png) |

**Observed** — Both calls succeed. The second changes only F2:F3. Both now say East but the items and charges still belong to West. All four formulas match in diff. [Closing and reopening](cases/copy87/py-reopen.xlsx) between calls gives the same result. Both controls give Coffee and Bread for 200 and 300.

**Expected** — The `classic.advanced-filter` entry in `docs/guide/skinning/catalogue.json` says it copies matching rows. Explain how reusing the output can leave old fields in place. Blank F1 starts a three-column copy. Once it contains Branch it selects just that field. Specify the full heading range on the next call. The source and output occupy separate columns throughout. [Excel’s two-call result is unchecked](excel-questions.md).

**Reproduction** — 2/2 fresh installations each of Python, Node, C# and C. Use orders.xlsx with [extract.mjs](cases/copy87/extract.mjs), [Extract.cs](cases/copy87/Extract.cs) or [extract.c](cases/copy87/extract.c) following [the language commands](extract-orders.md). All four libraries produced identical files per case. The shared checks across both reports covered 48 PDFs and 192 matching formulas including the inputs.
