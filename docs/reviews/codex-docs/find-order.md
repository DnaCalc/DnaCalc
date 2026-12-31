# Find sends North’s price correction to a hidden South order

**High for branch price updates.** The hidden price changes from 200 to 175. North still prints at 350 instead of 325. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`. Guides at `5af6e43007ba5f7f3a4c3191bd163c1e0278ba97`.

1. Put the released CLI on PATH in a fresh folder. Copy [filter.xlsx](cases/find31/filter.xlsx) to orders.xlsx. Run `dnacalc tui orders.xlsx` in a 126×26 terminal. Only North is shown. Both branches have an order 410 at 200. The two visible orders total 350.
2. Press Right, Down, Shift+Down and Alt+; for Visible Cells Only. The status changes from Count 3 to Count 2, Sum 815. These are North’s orders 405 and 410.
3. Press Ctrl+F, type `410` and press Enter. Read the address above the grid. Press Right once to reach the price. The top line now shows C3 and 200. The grid still jumps from row 2 to row 4.
4. Type `175` and press Enter. Press Ctrl+S, wait for Saved and press Ctrl+Q. Run `dnacalc get orders.xlsx C3 C4 C5 E2 F2`, `dnacalc diff orders.xlsx` and `dnacalc print orders.xlsx --out orders.pdf`.
5. On a fresh copy, after finding 410 press `/`, type `Find Next` and press Enter before pressing Right. Check for C4. Repeat on [table.xlsx](cases/find31/table.xlsx), which has the same filter on an Excel table.

| How the price was reached | Hidden South C3 | Visible North C4 | Printed North total |
|---|---:|---:|---:|
| [First match](cases/find31/filter-search.xlsx) | **175** | 200 | **350** |
| [Find Next](cases/find31/filter-next.xlsx) | 200 | 175 | 325 |
| Down from B2, then Right | 200 | 175 | 325 |
| First match, then undo the edit | 200 | 200 | 350 |

**Observed** — Find selects B3 outside the two visible cells. Right stays on that hidden row. The address is visible, but the row and its branch never appear and there is no warning. The first visible 410 still costs 200. Searching directly for 200 in the visible prices also changes South. Starting at B2 without selecting a range gives the same result. All three formulas pass diff.

**Expected** — The command catalogue describes Visible Cells Only as narrowing the selection. Sections 3 and 9 of `docs/user/classic-grid.md` describe visible-cell navigation and a search scope called Original selection. The terminal's Find prompt offers no scope choice. Readers need to know that Find can leave even a visible-only selection and put the next edit in an invisible row. Show the hidden match or flag it before accepting an edit. Check the address against the visible row numbers and use Find Next to move past a hidden result. Excel search behaviour was not checked.

**Reproduction** — 2/2 fresh directories with [branch.py](cases/find31/branch.py) using libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`, then [lookup.py](cases/find31/lookup.py) with Python 3 and pexpect. All 26 terminal sessions exited successfully. Checked all 26 PDFs. On [unfiltered.xlsx](cases/find31/unfiltered.xlsx), the first match is the same South order, visibly marked South.
