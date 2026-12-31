# Moving the rush delivery line approves a 1,400 order against a limit of 1,100

**High for purchasing.** The current cost stays correct. The What-if Data Table used to approve more deliveries keeps testing the old cell. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Guides at `32db7eddedbaaa82d24867f422fecafc1e3dbca7`.

1. Put the released CLI on PATH. In a fresh folder copy [loads.xlsx](cases/rush78/loads.xlsx) to move.xlsx and run `dnacalc tui move.xlsx --locale en-US` in a 126×22 terminal. Five regular loads cost 100 each. One rush load costs 300. D3:F6 shows the cost and decision for one to four rush loads.
2. Press Ctrl+G, type `A3:C3` and press Enter. Press Ctrl+X. Use Ctrl+G to go to A7, press Enter and paste with Ctrl+V. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get move.xlsx B4 B7 E5 F5`, `dnacalc diff move.xlsx` and `dnacalc print move.xlsx --out move.pdf`. Compare the three-load decision with the original. Check it by entering the quantity directly with `dnacalc set move.xlsx B7 3 --out three.xlsx` and `dnacalc get three.xlsx B4`.
4. Repeat from fresh copies, once pressing Ctrl+Z before saving and once pressing Ctrl+Z then Ctrl+Y. [term.py](cases/rush78/term.py) repeats the three terminal sessions from loads.xlsx with Python 3 and pexpect.

| [Original](cases/rush78/loads.png) | [After moving Rush](cases/rush78/move.xlsx) |
|---|---|
| ![Three rush loads cost 1,400 and say HOLD](cases/rush78/loads.png) | ![One to four rush loads all cost 800 and say ORDER](cases/rush78/move.png) |

**Observed** — B4 now reads `=B2*C2+B7*C7`. The current order still costs 800. The table uses B3, now empty, so all four alternatives also cost 800. Both HOLD decisions disappear. Entering three in B7 gives 1,400. All ten formulas match on recalculation. Undo restores both holds. Redo loses them again.

**Shifting the inputs down** — In another empty folder install the released wheel as in `docs/guide/libraries/python.md`. Run [cost.py](cases/rush78/cost.py) with Python 3. It generates the original workbook, repeats the move and calls Insert with Shift down on A2:C2 in a separate copy. The table itself is outside the selection. Compare [py-insert.xlsx](cases/rush78/py-insert.xlsx) with the whole-row and rebuilt controls.

![The cost of three rush loads now appears as 600, with ORDER](cases/rush78/py-insert.png)

| Change | Rush quantity | Table input | Cost at three | Decision |
|---|---|---|---:|---|
| Original | B3 | B3 | 1,400 | HOLD |
| Cut to row 7 | B7 | B3 | 800 | ORDER |
| Shift A2:C2 down | B4 | B3 | 600 | ORDER |
| Insert whole row 2 | B4 | B4 | 1,400 | HOLD |
| Shift and set the table input again | B4 | B4 | 1,400 | HOLD |

After the partial shift, B3 holds the regular count. The table now prices three regular loads and one rush load. The saved dataTable element still has `r1="B3"`. The library’s Range.Formula2 for E5 reads `=TABLE(,B3)`.

**Expected** — The catalogue describes classic.data-table as giving the formula result for each trial. Moving the inputs should preserve which quantity varies or refuse the move. The Linux terminal and library object model guides should tell readers to check the table input separately after moving cells. Here inserting the entire row or selecting the new rush cell as the column input kept the projections correct. [Excel behaviour is open](excel-questions.md).

**Other languages** — Put loads.xlsx in each fresh working folder. Install the local package as in javascript.md and run [cost.mjs](cases/rush78/cost.mjs) with Node. Add DnaCalc.Excel from the two local packages to a new .NET 10 console project as in csharp.md. Use [Cost.cs](cases/rush78/Cost.cs) as Program.cs and run `dotnet run`. For C follow c.md through unpacking and exporting the paths. Put [cost.c](cases/rush78/cost.c) and loads.xlsx in the unpacked directory and run `cc cost.c $(pkg-config --cflags --libs dnacalc) -o cost && ./cost`.

**Reproduction** — 2/2 fresh folders for each route. Checked 36 saved workbooks, 36 PDF prints, direct three-load costs after reopening and 360 formula matches. In both runs of [pair.py](cases/rush78/pair.py) with the wheel, varying both counts gave 12 wrong costs out of 12 after shifting A2:C2 down and 9 out of 12 after cutting the rush line. Reversing the axes gave the same counts. Whole-row insertion and rebuilding passed all 12 in both directions.
