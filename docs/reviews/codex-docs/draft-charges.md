# Changing a rate in two estimates adds 1,200 to the bill before approval

**High.** Replace turns two text entries into working formulas. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh folder put the Linux CLI on PATH and install the published wheel following `docs/guide/libraries/python.md`. Run [drafts.py](cases/jobs86/drafts.py) with Python 3. The call-out costs 75. Two estimates in B3:B4 are still awaiting approval. The shared library guide says strings starting with an equals sign stay text inside a list. The script uses that method and also formats the two cells as Text.
2. Check [text.xlsx](cases/jobs86/text.xlsx) with `dnacalc get text.xlsx B3 B4 B5`. B3 and B4 hold the strings `=5*125` and `=3*125`. Only B5, the sum, has a formula. Compare with [quoted.xlsx](cases/jobs86/quoted.xlsx), where each entry was typed with an initial apostrophe. Both originals print identically.
3. On each fresh open the script calls the object model’s Replace on B3:B4. It replaces just the digits 125 with 150 using partial matches. It does not replace or insert an equals sign. Run `dnacalc get py-replace-text.xlsx B3 B4 B5`, `dnacalc diff py-replace-text.xlsx` and `dnacalc print py-replace-text.xlsx --out bill.pdf`. Repeat for py-replace-quoted.xlsx with a different output name.
4. From the original try the entry method in section 2 of `docs/guide/LINUX.md` with `dnacalc set text.xlsx B3 '=5*150' B4 '=3*150' --out cli-text.xlsx --json`. Check B5 again. Compare with the [list update](cases/jobs86/py-list-text.xlsx) from the script.

![Both originals have two estimates and only 75 due](cases/jobs86/text-crop.png)

| [Replace on the list entries](cases/jobs86/py-replace-text.xlsx) | [Replace on the apostrophe entries](cases/jobs86/py-replace-quoted.xlsx) |
|---|---|
| ![Parts and labour now count toward 1275 due](cases/jobs86/py-replace-text-crop.png) | ![The rate changes and only 75 is due](cases/jobs86/py-replace-quoted-crop.png) |

**Observed** — Replace returns True in both files. In the first, B3 and B4 still have the Text format, but HasFormula becomes True. The bill includes 750 for parts and 450 for labour. All three formulas pass diff. In the second, the revised estimates stay text and only 75 is due. The [CLI edit](cases/jobs86/cli-text.xlsx) and list update also keep 75. Replacing 125 with itself leaves both estimates alone. The same conversion occurs with the list in [General cells](cases/jobs86/general.xlsx).

**Expected** — A rate change in a text estimate should leave the approval decision alone. The catalogue describes Replace as changing matches. Readers using the object model should know it can reinterpret the entire entry as a formula even while the cell remains formatted as Text. For a rate revision, write the updated strings back together as a list. [Excel behaviour is unchecked](excel-questions.md).

**Other languages** — Use the three originals text.xlsx, quoted.xlsx and general.xlsx in fresh folders. Follow javascript.md and run [drafts.mjs](cases/jobs86/drafts.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, use [Drafts.cs](cases/jobs86/Drafts.cs) as Program.cs and run `dotnet run`. Follow c.md through the directory and environment steps, put the inputs and [drafts.c](cases/jobs86/drafts.c) there and run `cc drafts.c $(pkg-config --cflags --libs dnacalc) -o drafts && ./drafts`.

**Reproduction** — 2/2 fresh installations per language. All four saved identical files for each Replace case. Verified full recalculation on reopening, 44 PDFs and 76 formula matches including the controls.
