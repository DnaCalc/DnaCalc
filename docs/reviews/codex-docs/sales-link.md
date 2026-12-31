# Confirming South’s formula replaces its sales with North’s

**Data loss — a saved link changes even when the person types nothing.** Linux x64, CLI v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, guides at `f892b84e054faeac5a4a4eb4696c398e02beb184`.

1. Put the released CLI on PATH. In an empty directory copy [normal.xlsx](cases/branches52/normal.xlsx) to sales.xlsx. The stored links point to North/Sales.xlsx and South/Sales.xlsx. The two sales files need not be open or present. To create all the files locally, install the wheel as in `docs/guide/libraries/python.md` and run [start.py](cases/branches52/start.py) with Python 3.
2. Run `dnacalc get sales.xlsx B1 B2 B3`. Check for sales of 150 and 250 and a total of 400. B1 uses link [1], B2 uses [2].
3. Run `dnacalc tui sales.xlsx`. Press Right and Down to reach B2. Press F2, then Enter without typing. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
4. Repeat get. Run `dnacalc diff sales.xlsx` and `dnacalc print sales.xlsx --out sales.pdf`. Repeat from fresh copies, including the other starting files below.

| Starting file | Confirm | North | South | Printed total |
|---|---|---:|---:|---:|
| North linked first | B2 | 150 | 150 | **300** |
| [South linked first](cases/branches52/reverse.xlsx) | B1 | 250 | 250 | **500** |
| [Different filenames](cases/branches52/normal-distinct.xlsx) | B2 | 150 | 250 | 400 |

**Observed** — The editor shows `=[Sales.xlsx]Sheet1!$B$1` with no folder. In the [saved file](cases/branches52/normal-enter.xlsx) both formulas use [1]. All three formulas pass diff. Escape instead of Enter, Undo after Enter, and confirming the first link all kept 400. The order of the external links in the file determines which branch wins.

**Expected** — F2 should show the authored input, as described in `docs/user/classic-grid.md`. The Omarchy README advertises Excel’s keys for the terminal. Confirming a formula should preserve its source or ask which file to use. Explain that two links can look identical in the editor. Use Escape for inspection, check link numbers with get and give branch books distinct filenames before linking them.

**Reproduction** — 2/2 fresh folders per route. [repeat.py](cases/branches52/repeat.py) uses Python 3 and pexpect after start.py. Verified 32 terminal sessions and 44 saved or starting reports against get, diff and PDF. Repeated the three table rows twice more with neither sales file present. All six totals agreed. In the CLI, setting B2 to the full South path also selected [1]. Setting it to `=[2]Sheet1!$B$1` preserved [2].

## The library examples can lose the second source while making the report

1. In a fresh folder with the published wheel run `python3 pair.py` using [pair.py](cases/branches52/pair.py). It creates both sources and writes each formula with the **full absolute path**. It varies the order of opening the workbooks separately from the order of writing B1 and B2.
2. To repeat on those inputs with the published Node package, run [pair.mjs](cases/branches52/pair.mjs) with Node. For .NET 10 use [Pair.cs](cases/branches52/Pair.cs) as Program.cs in a console project with DnaCalc.Excel 0.3.1 and run `dotnet run`.
3. Compare `dnacalc get py-same-NS-NS.xlsx B1 B2 B3` with the same command on py-same-NS-SN.xlsx and py-different-NS-NS.xlsx. The prefixes for Node and C# are js and cs.

**Observed** — Even after a full calculation the first two totals are 300 and 500. Each file contains only the first link entered, in either opening order. Changing South’s filename to Other.xlsx gives two links and 400 in all controls. This differs from the [short name lookup](monthly-files.md). There is no Workbooks lookup, and giving both paths in full fails here.

**Reproduction** — 2/2 fresh runs per language. Checked all 48 files, 144 formula matches and 48 PDFs. Excel’s handling of these files is [unverified](excel-questions.md).
