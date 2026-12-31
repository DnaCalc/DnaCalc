# Fill Down copies a hidden branch's 200 into North or overwrites it with 150

**Data loss risk in the terminal.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `1f58442364ba29018e67f290ee02708e8a335cf1`. This is a gap in the keyboard instructions. I have not verified Excel's treatment of a filtered source.

1. Put the released CLI on PATH. In a fresh folder copy [budget.xlsx](cases/revisions/budget.xlsx) to trial.xlsx. Run `dnacalc tui trial.xlsx --locale en-US` at 126 columns by 26 rows. North has 150 and 65. The filter hides South's 200 between them. The aim is to give both North entries the same budget of 150.
2. Press Right and Down to B2. Press Down again to B4, the next visible cell. Press Alt+; for Visible Cells Only and Ctrl+D for Fill Down. Press Ctrl+S, wait for Saved and quit with Ctrl+Q.
3. Run `dnacalc get trial.xlsx B2 B3 B4 B5`, `dnacalc diff trial.xlsx` and `dnacalc print trial.xlsx --out trial.pdf`.
4. Repeat from fresh copies. From B2 press Shift+Down and Ctrl+D to fill the span. Try Alt+; between those keys on another copy. Finally, at B2 press Ctrl+C, Down and Ctrl+V instead of filling.
5. For the horizontal version use [months.xlsx](cases/filtered-sales/months.xlsx). Press Down to January in A2. Use Right, Alt+; and Ctrl+R to fill February in C2. Compare Shift+Right then Ctrl+R. B2 is a hidden draft. Read A2 through D2.

| Action from the first visible amount | Hidden amount | Second visible amount | Printed total |
|---|---:|---:|---:|
| [Move, Visible Cells Only, Fill](cases/fill35/budget-single.xlsx) | 200 | **200** | **350** |
| [Extend, Fill](cases/fill35/budget-span.xlsx) | **150** | 150 | 300 |
| Extend, Visible Cells Only, Fill | 200 | 65 | 215 |
| [Copy, move, Paste](cases/fill35/budget-copy.xlsx) | 200 | 150 | 300 |

**Observed** — With one destination selected, Fill takes the hidden neighbour, even after Visible Cells Only. Omitting Alt+; gives the same 350. Extending instead gives the intended printed 300 but silently replaces South's 200. There is no overwrite review. Narrowing the extended selection refuses the fill. Ctrl+Z after filling the span restores all three inputs. [One cell](cases/fill35/months-single.xlsx) and [the span](cases/fill35/months-span.xlsx) gave the same results with Fill Right. All formulas passed diff.

**Expected** — Sections 4 and 5 of `docs/user/classic-grid.md` describe a review before filling occupied cells and a fill from the first selected row or column. The terminal introduction in `docs/user/README.md` should explain where its keys differ. Warn that a single destination reads the physically adjacent cell, and extending to the next visible cell includes the intervening hidden data. A warning identifying the hidden source or replacement would help. Copying the one visible amount directly to the other kept the hidden entry intact.

**Reproduction** — 2/2 fresh folders for each route in both directions. Run [fill.py](cases/fill35/fill.py) with Python 3 and pexpect beside budget.xlsx and months.xlsx. Checked the hidden rows and columns, saved values, 36 formula matches and all 24 printed pages.
