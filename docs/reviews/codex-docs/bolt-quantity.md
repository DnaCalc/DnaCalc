# Advanced Filter prints 25 bolts for an order of 25,000 and the check says MATCH

**High for dispatch.** Copying a filtered list leaves the output cells’ old number format in place. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides and recorded results at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In an empty folder put the released CLI on PATH. Install the release wheel as in `docs/guide/libraries/python.md`. Run [quantity.py](cases/bolt87/quantity.py) with Python 3. It sets up three lists and calls the object model’s AdvancedFilter in copy mode on A1:B4. D1:D2 asks for Qty greater than 20. Output starts at blank G1.
2. Print [scale.xlsx](cases/bolt87/scale.xlsx) with `dnacalc print scale.xlsx --out start.png`. Repeat with [clean.xlsx](cases/bolt87/clean.xlsx) and another output name. Both PNGs are identical. H2:H8 is empty in each. Only scale.xlsx has an old format of `0,` there, which displays quantities in thousands.
3. Run `dnacalc get py-scale.xlsx B4 H2 D5 --json`, `dnacalc diff py-scale.xlsx` and `dnacalc print py-scale.xlsx --out pick.pdf`. Compare with py-clean.xlsx. Read Qty beside Bolts on the right.
4. Check the third case, [record.xlsx](cases/bolt87/record.xlsx), against `AdvancedFilter.Stale.known.blank` in `docs/plan/windows-evidence/ww22/extra/observations.jsonl`. The test uses the same three items a, b, c with quantities 5, 15 and 25, the same old entries and `0.000` on G1:H8. Run `dnacalc print py-record.xlsx --out recorded.pdf`.

| [Old format](cases/bolt87/py-scale.xlsx) | [General](cases/bolt87/py-clean.xlsx) |
|---|---|
| ![Bolts 25000 on the left and 25 on the right, MATCH](cases/bolt87/py-scale-crop.png) | ![Both lists show 25000 bolts](cases/bolt87/py-clean-crop.png) |

**Observed** — H2 holds 25000 both times. The copied quantity prints as **25** on the old form and **25000** on the clean one. H2’s Text gives the same two readings. The copied heading is Qty in both cases. D5 checks equality with the source, so both print MATCH and pass diff.

![The recorded case prints 25 on the left and 25.000 on the right](cases/bolt87/py-record-crop.png)

**Expected** — In the project’s Excel 16.0.20625.20108 reading, G1:H2 becomes General and H2 displays 25. In [the Linux output](cases/bolt87/py-record.xlsx) all four cells retain `0.000` and H2 displays 25.000. All 16 values in G1:H8 agree with the recording. The `classic.advanced-filter` description in `docs/guide/skinning/catalogue.json` and the library object model instructions should tell readers that copying can retain an old display scale. Use General on the blank destination for this list and check the displayed quantities. Only the third case has a recorded Excel result.

**Reproduction** — 2/2 fresh installations per language. Copy record.xlsx, scale.xlsx and clean.xlsx to each folder. Follow javascript.md and run [quantity.mjs](cases/bolt87/quantity.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, put [Quantity.cs](cases/bolt87/Quantity.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put [quantity.c](cases/bolt87/quantity.c) and the inputs there and run `cc quantity.c $(pkg-config --cflags --libs dnacalc) -o quantity && ./quantity`. Checked 24 PDFs, 16 formula matches and the saved formats after reopening.
