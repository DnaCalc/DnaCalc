# One press of Left picks a hidden draft price and cuts an invoice by 330

**High for billing.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `8329dced3bab40bb999957d547e3484aab89471e`. Tested the terminal. Excel and graphical Classic unchecked.

1. In a fresh folder with the released CLI on PATH, copy [column.xlsx](cases/point33/column.xlsx) to bill.xlsx. Run `dnacalc tui bill.xlsx --locale en-US` in a 110×24 terminal. The visible columns are Units, Price and Bill. C holds hidden draft prices.
2. Press Right twice and Down to D2. Press Left once. The selection goes to the visible 150 in B2. Press Right to return to D2.
3. Type `=`, press Left once again, type `*A2` and press Enter. The displayed amount is 450, as expected for three units at 150.
4. Press Up, Shift+Down twice and Ctrl+D to fill the bill. Save with Ctrl+S, wait for Saved and quit with Ctrl+Q. Run `dnacalc text bill.xlsx`, `dnacalc diff bill.xlsx` and `dnacalc print bill.xlsx --out bill.pdf`.
5. Repeat in fresh copies. In step 3 type `=B2*A2` directly, or use two presses of Left after `=`.

| How the price was chosen | First formula | Printed charges | Total |
|---|---|---|---:|
| [Left once](cases/point33/column-point.xlsx) | `=C2*A2` | 450, 560, 40 | 1,050 |
| [Type B2](cases/point33/column-type.xlsx) or Left twice | `=B2*A2` | 450, 800, 130 | 1,380 |

**Observed** — In Point mode the first Left inserts C2. The input line shows the address. The draft and approved prices happen to agree on the first item. The PDF shows four units at 200 beside a charge of 560 and two at 65 beside 40. It omits the draft prices of 140 and 20 that explain those charges. All four formulas pass diff.

**Expected** — Sections 2 and 3 of `docs/user/classic-grid.md` describe pointing by arrow and movement by one visible cell. The CLI advertises Excel’s keys. Someone using the same arrow from the same cell needs to know that pointing counts hidden columns while navigation skips them. The terminal guide should tell readers to check the address before filling, or type the visible reference. The guidance gap is clear. Whether Excel also changes the arrow’s meaning here is unverified.

**Reproduction** — 2/2 fresh directories per route. With [the draft in a hidden row](cases/point33/row.xlsx), start at B4 using Down twice and Right, type `=`, press Up, type `*B1`, then Enter, Up, Shift+Right twice and Ctrl+R. [Up picks B3](cases/point33/row-point.xlsx) and the total is again 1,050. Typing B2 or pressing Up twice gives 1,380. [draft.py](cases/point33/draft.py) runs both orientations and all controls with Python 3, pexpect and the released libraries-v0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`. Checked all 12 PDFs, hidden bands and 48 saved formula results.
