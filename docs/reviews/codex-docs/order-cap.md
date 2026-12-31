# Copying a six-unit limit into a Stop rule lets the shop invoice twenty

**High for order entry.** Linux x64, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `fbcf6639f927f8a23733b1e7fdf0ba98ccb45597`.

1. In an empty folder install the published wheel as in `docs/guide/libraries/python.md`. Run `python3 cap.py` using [cap.py](cases/cap68/cap.py). In [base.xlsx](cases/cap68/base.xlsx) milk has a limit of 10, bread 12 and tea 6. The default is 20. E1 selects Tea and E2 starts at three units.
2. Compare the preview, E3 and the Stop rule. The script previews `=IFERROR(XLOOKUP(E1,A2:A4,B2:B4),20)`, sets E3 to that formula and copies its text with `b.formula("E3")`. The script uses that text as the maximum for a whole-number Stop rule on E2. It calls `Validation.Add` with the less-than-or-equal operator. Check the entry of 10 before the rule is saved. Then try the rule that uses `=E3` as the maximum.
3. With the released CLI on PATH, run `dnacalc set copy.xlsx E2 10 --out ten.xlsx --json`, `dnacalc get ten.xlsx E2 E3 E4 E5 E7`, `dnacalc diff ten.xlsx` and `dnacalc print ten.xlsx --out ten.pdf`. Repeat the edit on cell.xlsx with a new output name.
4. On fresh copies run `dnacalc tui copy.xlsx --locale en-US` in a 126×26 terminal. From A1 press Right four times and Down. Type `20`, press Enter, Escape and Ctrl+S. Wait for Saved and quit with Ctrl+Q. Check E2 and E7. Repeat with 6, 10 and 21 and with the other inputs below. [enter.py](cases/cap68/enter.py) runs all 24 sessions with Python 3 and pexpect.

| Stop rule on E2 | 6 | 10 | 20 | 21 |
|---|---|---|---|---|
| [Copy E3’s formula](cases/cap68/copy.xlsx) | 450 | **750** | **1,500** | Stop |
| [Custom comparison with the same text](cases/cap68/custom.xlsx) | 450 | **750** | **1,500** | Stop |
| [Refer to E3](cases/cap68/cell.xlsx) | 450 | Stop | Stop | Stop |
| [Use _xlfn.XLOOKUP in the rule](cases/cap68/prefix.xlsx) | 450 | Stop | Stop | Stop |
| [Use VLOOKUP with exact match](cases/cap68/older.xlsx) | 450 | Stop | Stop | Stop |

**Observed** — The preview reports no problems and gives 6. The sheet says 6 too. Before the first save, the rule accepts 10 and reports Validation.Value True while E4 says FALSE. The [terminal order for 20](cases/cap68/tui-copy-20.xlsx) shows 14 excess units. The CLI also accepts it with zero refusals. All four formulas pass diff. Using [XLOOKUP’s own fallback](cases/cap68/missing.xlsx) without IFERROR makes the rule unavailable even for six units.

**Expected** — The Stop rule should enforce six, or report that the test is unavailable. Section 18 of `docs/user/classic-grid.md` describes rejection of invalid entries. The shared library README recommends a formula preview before use. The object model instructions should warn that previewing the text and checking it in a cell can both succeed while the rule uses the fallback for every product. Keeping the calculation in E3 and referring to that cell worked.

## The same order passes Stop and turns red

Run [warning.py](cases/cap68/warning.py) beside base.xlsx. It gives the identical lookup to the maximum and the red warning on E2. In [the saved order](cases/cap68/warning-10.xlsx), the worksheet and conditional formatting store `_xlfn.XLOOKUP`. The maximum stores `XLOOKUP`. The difference already affects entry before saving. Both the red fill and the positive validation result persist after full calculation and reopening.

![The accepted order shows ten units in red, a limit of six and an invoice of 750](cases/cap68/warning-10.png)

[Six units print without a warning](cases/cap68/warning-6.png). The file spelling on load is covered by dc-xrxb. The discrepancy here starts when a script creates a rule from the library’s own formula text.

## Repeat in the other libraries

1. In a new folder beside base.xlsx install the local npm archive as in javascript.md. Run `node cap.mjs` with [cap.mjs](cases/cap68/cap.mjs).
2. In a fresh .NET 10 console project add DnaCalc.Excel from the two local packages as in csharp.md. Use [Cap.cs](cases/cap68/Cap.cs) as Program.cs and run `dotnet run` beside base.xlsx.
3. Follow c.md through the directory and export commands. Put base.xlsx and [cap.c](cases/cap68/cap.c) there. Run `cc cap.c $(pkg-config --cflags --libs dnacalc) -o cap && ./cap`.

**Reproduction** — 2/2 fresh installations or extractions per language. Each accepted ten when given the formula text. Referring to E3 kept the original three. Checked 48 terminal sessions, 48 CLI edits, 82 PDFs and 328 formula matches.

In both runs [matrix.py](cases/cap68/matrix.py) tried 1 through 21 units of each product and an unlisted coffee. Each copied rule allowed 32 excess orders out of 84. The three controls made all 84 decisions correctly. [change.py](cases/cap68/change.py) varied the fallback in Add and Modify. A fallback of zero also blocked legitimate orders. The sheet’s limit remained six.

## Other limits

Run [alternatives.py](cases/cap68/alternatives.py) beside base.xlsx after installing the wheel. All 13 formulas returned six in E3. Every formula used IFERROR with a fallback of 20. Each rule was tested with 6, 7, 20 and 21 units.

| Calculation inside IFERROR | Accepted when copied as text | Accepted with =E3 |
|---|---|---|
| XLOOKUP, INDEX with XMATCH or FILTER, MAXIFS, MINIFS, IFS, SWITCH, IFNA around VLOOKUP | 6, **7, 20** | 6 |
| INDEX with MATCH, VLOOKUP, SUMIF, SUMIFS, IF | 6 | 6 |

All five settings gave the same results in two runs, 1,040 entry decisions in total. The settings were en-US, en-ZA, de-DE, fr-FR and ja-JP.

## When a supplier adds a new limit

1. Run [orders.py](cases/cap68/orders.py) beside base.xlsx. Tea starts outside the list with the default limit of 20. Add Tea with a limit of six and try ordering ten. The current order is three units.
2. Compare `dnacalc get order-product-cell.xlsx B4 E2 E3 E7` with the same reads on order-add-cell.xlsx and order-add-text.xlsx.

| How Tea is added | Limit in E3 | Rule copies text | Rule refers to E3 |
|---|---:|---:|---:|
| Product first below the table | 20 | 750 | 750 |
| Limit formula first | 6 | 750 | Stop, keeps 225 |
| Explicitly add the row before writing | 6 | 750 | Stop, keeps 225 |

The [table boundary](catalogue-row.md) matters as well. Check that the new limit reached E3 before relying on that cell. Repeated in two fresh folders. The six orders agreed on reopening, across 12 additional PDFs and 60 formula checks.
