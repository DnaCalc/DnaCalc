# Copying East’s orders above the list erases the entire original list

**Data loss.** Even a search that finds nothing deletes four orders worth 1,300. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In an empty folder put the released CLI on PATH and install the local wheel as in `docs/guide/libraries/python.md`. Use [orders.xlsx](cases/copy87/orders.xlsx) or make it with [orders.py](cases/copy87/orders.py). Run `dnacalc get orders.xlsx E10 E11`. A9:C13 contains a header and four orders totalling 1,300. A1:C8 is empty.
2. Run [extract.py](cases/copy87/extract.py) with Python 3. The first case uses the object model to call AdvancedFilter in copy mode on A9:C13, with D4:D5 as criteria and A1 as the destination. East has two orders, so the output fits in A1:C3 with five clear rows below it.
3. Run `dnacalc get py-above.xlsx A9 B10 C13 E10 E11 E12 --json`, `dnacalc diff py-above.xlsx` and `dnacalc print py-above.xlsx --out above.pdf`. Compare with [py-beside.xlsx](cases/copy87/py-beside.xlsx) where only the destination changes to F1.
4. In [py-empty.xlsx](cases/copy87/py-empty.xlsx) the search is for South. No orders qualify. Check A9:C13 and E10:E12 again.

| [Before](cases/copy87/orders.xlsx) | [After copying to A1](cases/copy87/py-above.xlsx) |
|---|---|
| ![Four orders below the empty destination](cases/copy87/orders-crop.png) | ![Two East orders above and the original list missing](cases/copy87/py-above-crop.png) |

**Observed** — The copy succeeds and the new rows total 500. Every original cell including the headings is empty. The checks at E10 and E11 now give zero and all four formulas pass diff. Searching for South leaves only the new headings. Copying to F1 preserves all four originals. The saved worksheet XML confirms that the orders were erased.

**Expected** — `classic.advanced-filter` in `dnacalc skin catalogue --json` and `docs/guide/skinning/catalogue.json` describes copying matching rows to another place. A reader needs to know that a copy can destroy its source even when the two lists do not overlap. Reserve columns with nothing of value underneath. The [second copy](second-extract.md) has a separate risk. The repository’s Excel capture in `docs/plan/windows-evidence/ww22/extra` shows clearing isolated old output in G8 with the source in A:B. It does not establish [what Excel does when the source is below the destination](excel-questions.md). This is a documentation gap regardless of Excel parity.

**Reproduction** — 2/2 fresh installations per language. For Node install the local package as in javascript.md and run [extract.mjs](cases/copy87/extract.mjs). In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, put [Extract.cs](cases/copy87/Extract.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put orders.xlsx and [extract.c](cases/copy87/extract.c) there and run `cc extract.c $(pkg-config --cflags --libs dnacalc) -o extract && ./extract`. The four languages wrote identical files per case.

In each run [matrix.py](cases/copy87/matrix.py) also checked 64 layouts, starting the source at rows 9, 25, 100 and 1,000. With destination A1, B1, C1 or D1 the last original row lost three, two, one or zero fields respectively. This held with or without Unique and with two or zero matches.
