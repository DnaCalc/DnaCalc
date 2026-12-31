# Clearing one visible budget erases 13 entries, including other branches’ figures

**Data loss risk in the terminal and in scripts.** Documentation gap at `1f58442364ba29018e67f290ee02708e8a335cf1`. Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, libraries-v0.3.1 at `acc14436c7841b54be57c6c4e8afca6860dace9e`.

1. In a fresh folder put the released CLI on PATH. Copy [South.xlsx](cases/budgets38/South.xlsx) to trial.xlsx. The task is to clear the selected branch’s manually entered budgets before the next allocation. B2:B4 contains 150, 200 and a formula giving 65. Only South’s 200 is visible. Revised amounts in C total 340.
2. Run `dnacalc skin catalogue --json`. Look up `grid.select-visible` and `grid.select-constants`. Run `dnacalc tui trial.xlsx --locale en-US` in a 126×26 terminal.
3. Press Ctrl+G, type `B2:B4` and press Enter. Check Count 3 and Sum 415. Press `Alt+;` for Visible Cells Only. The selection is now B3. Press `/`, type `Select Constants` and press Enter. **Count jumps to 13 and Sum to 690.**
4. On this test copy press Delete, Ctrl+S, wait for Saved and quit with Ctrl+Q. Run `dnacalc text trial.xlsx`, `dnacalc diff trial.xlsx` and `dnacalc print trial.xlsx --out trial.pdf`.
5. Repeat on [North.xlsx](cases/budgets38/North.xlsx), where two cells remain visible. On fresh South copies leave out Select Constants, then try the original sequence with Ctrl+Z before saving. [keys.py](cases/budgets38/keys.py) runs the four trials with Python 3 and pexpect beside both originals.

| Filter and action | Cells cleared | All budgets B6 | All revisions C6 |
|---|---|---:|---:|
| [South, both commands](cases/budgets38/south-clear.xlsx) | All 13 constants | **65** | **0** |
| South, Visible Cells Only | B3 | 215 | 340 |
| North, both commands | B2 | 265 | 340 |
| South, both commands then Undo | None | 415 | 340 |

**Observed** — The second command expands the selection from one amount to every constant on the sheet. Delete removes the headings, branch labels, hidden 150 and all three revisions. The print contains only four numbers. All five formulas pass diff. With two visible budgets, Select Constants correctly leaves the formula alone and stays inside the selection.

**Library check** — In a new folder install the local wheel and npm archive as in the Python and JavaScript guides. Run `python3 reset.py` with [reset.py](cases/budgets38/reset.py) to make both originals, then `node reset.mjs` with [reset.mjs](cases/budgets38/reset.mjs). On B2:B4, SpecialCells(12) returns B3 for South. Calling SpecialCells(2) on that returns A1:C3, A4:A6 and C4. ClearContents saves the same loss in both languages. Using Application.Intersect with the visible range first [kept the other entries](cases/budgets38/guarded-South.xlsx).

**Expected** — The catalogue describes Select Constants as finding constants among the selected cells. Section 9 of `docs/user/classic-grid.md` explains that Go To Special searches the whole sheet from one cell. This may be intentional. The command description and library examples should warn that filtering a larger range to one result can trigger the same expansion. Check the count before Delete. For scripts, find visible cells and constants separately on the original multi-cell range and clear only their intersection. Skip the edit if either search finds nothing or the intersection is empty. Excel behaviour unverified.

**Reproduction** — 2/2 fresh installations per language and 4/4 fresh terminal runs per route. Checked 24 saved files, their printed pages and 120 formula matches. Eight more terminal saves matched the first runs. I also tried the separate searches in 812 Python tests on three to six rows. All 600 nonempty intersections cleared exactly the intended amounts. The other 212 needed no edit.
