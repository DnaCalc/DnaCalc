# Subtotal prints West’s 1,610 under a till that East does not have

**High for daily reconciliation.** The branch label is wrong even with distinct till numbers. The saved formulas and grand total all check out. Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `83a144b5fc495421b2d542a5e0509e84bb842805`.

1. In a fresh directory put the released CLI on PATH. Copy [Different.xlsx](cases/till87/Different.xlsx), [Plain.xlsx](cases/till87/Plain.xlsx), [New.xlsx](cases/till87/New.xlsx) and [Fixed.xlsx](cases/till87/Fixed.xlsx). Print the first two with `dnacalc print Different.xlsx --out first.png` and `dnacalc print Plain.xlsx --out second.png`. The prints are identical. West uses till 07 and East uses 08.
2. Install the local wheel as in `docs/guide/libraries/python.md` and run [tills.py](cases/till87/tills.py) with Python 3. It calculates each file and calls Subtotal on A1:D5 at each change of Till, summing Net and With tax. It saves both the full sheet and the level 2 outline.
3. Run `dnacalc get py-Different.xlsx A4 C4 A7 C7 C8`, `dnacalc diff py-Different.xlsx` and `dnacalc print py-Different.xlsx --out full.pdf`. Repeat on [py-Plain.xlsx](cases/till87/py-Plain.xlsx) with another output name.
4. Print short-New.xlsx and short-Fixed.xlsx. Here each region uses number 07. The two ungrouped sheets again print identically. With the rule, the summary now combines both tills under East.

![West 07 twice, followed by East 07 Total of 1610](cases/till87/py-Different-crop.png)

**Observed** — In [the grouped sheet](cases/till87/py-Different.xlsx), A4 stores the text **East 07 Total**. Both source rows still say West 07, and D2:D3 say West. The only East till is 08, with 575 after a credit. With direct formatting, A4 says West 07 Total. Both versions give 2,185 and match all ten formulas. The difference is in how the region appears in A. Both use numbers. Different.xlsx has a base format of `"East "00` and a rule for West rows that changes it to `"West "00`. Plain.xlsx applies the same two formats directly.

| [With the rule](cases/till87/short-New.xlsx) | [Direct formats](cases/till87/short-Fixed.xlsx) |
|---|---|
| ![East credited with the full 2185](cases/till87/short-New-crop.png) | ![West 1610 and East 575](cases/till87/short-Fixed-crop.png) |

**Expected** — A subtotal for two West sales should identify West. The `classic.subtotal` entry in `dnacalc skin catalogue --json` describes summarising at each change in a column. Explain that the base format can supply both the grouping and the permanent summary text even when the printed column shows another region. Check the region against the details before folding the outline. Direct formats worked here. See also [ticket deletion](south-ticket.md) for a related comparison problem. [Excel behaviour is unchecked](excel-questions.md).

**Rebuild the inputs** — In an empty directory run [budget.py](cases/till87/budget.py) and then `bash edit.sh` using [edit.sh](cases/till87/edit.sh). This follows the three commands in `docs/user/agents.md` on [Budget.xlsx](cases/till87/Budget.xlsx), then applies the same 1,200 and tax formula to the three controls.

**Reproduction** — 2/2 fresh setups per language. For each use the four files from step 1. Install the local npm archive as in javascript.md and run [tills.mjs](cases/till87/tills.mjs) with Node. In a .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md, put [Tills.cs](cases/till87/Tills.cs) in Program.cs and run `dotnet run`. For C follow c.md through the directory and export commands. Put the files and [tills.c](cases/till87/tills.c) there and run `cc tills.c $(pkg-config --cflags --libs dnacalc) -o tills && ./tills`. All four wrote identical full sheets for each input. Python also folded the outlines. Checked 50 PDFs and 420 formula matches including the inputs.
