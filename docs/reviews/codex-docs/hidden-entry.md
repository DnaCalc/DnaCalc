# Enter and Tab put the next sales correction into a filtered-out branch

**High — a keyboard edit replaces another branch’s 200 with 90.** Linux x64, linux-v0.3.0 at `f1f21a8ac2a7d2717439b641d713d36bc50cd07c`, guides at `2bba8acff03a48263a7ccfde45d34d29d8ed648e`.

1. In a new folder put the released CLI on PATH and copy [visible.xlsx](cases/filtered-sales/visible.xlsx) to enter.xlsx. Run `dnacalc tui enter.xlsx`. The table is filtered to North. Its two sales show 150 and 65, with a subtotal of 215. South’s 200 is hidden in B3.
2. Press Right and Down to reach B2, then Shift+Down once. The two highlighted amounts are in rows 2 and 4. The status line counts three cells.
3. To update North's two sales, type `160`, press Enter, check the active address, type `90` and press Enter. Save with Ctrl+S, wait for Saved and exit with Ctrl+Q.
4. Run `dnacalc get enter.xlsx B2 B3 B4 B5 --json` and `dnacalc diff enter.xlsx`. Repeat on a fresh copy using Tab in place of the first Enter.
5. Try Down in place of the first Enter. Also try the original Enter sequence without extending the selection, or with Alt+; (Visible Cells Only) immediately after extending. To check all five routes, put [walk16.py](cases/filtered-sales/walk16.py) next to visible.xlsx and run `python3 walk16.py` with pexpect installed.

| Move after 160 | North B2 | Hidden South B3 | North B4 | North subtotal |
|---|---:|---:|---:|---:|
| [Enter](cases/filtered-sales/enter.xlsx) or Tab in the selection | 160 | **90** | 65 | 225 |
| Down in the selection | 160 | 200 | 90 | 250 |
| [Enter without extending](cases/filtered-sales/single.xlsx) | 160 | 200 | 90 | 250 |
| Enter after Visible Cells Only | 160 | 200 | 90 | 250 |

**Observed** — After the first Enter the address changes to B3 and the input line shows 200. Row 3 stays invisible. The next entry overwrites it without warning. The correct SUBTOTAL formula passes diff in every file. The filter and hidden row survive saving. This takes only ordinary typing and navigation, without any clipboard or fill operation.

**Expected** — The navigation table in `docs/user/classic-grid.md` says Enter and Tab walk visible cells inside a selection. The Omarchy README offers Excel's keys in the terminal. The next visible amount here is B4. The terminal guidance should explain the difference and tell readers to use Visible Cells Only before typing through a filtered selection, or to advance with Down in this column.

**Reproduction** — 2/2 fresh directories per route with separately generated tables. All ten 110×24 terminal sessions exited normally. Only the Linux terminal was tested.

**Hidden column check** — In a fresh directory open a copy of [months.xlsx](cases/filtered-sales/months.xlsx) with the same terminal command. Press Down, Shift+Right, type 160, press Tab, type 90 and press Enter. Save and quit. January and February are the visible months. The saved figures are January 160, hidden draft 90, February 65 and total 225. Pressing Alt+; after Shift+Right kept the draft at 200 and gave February 90 and total 250. Repeated in 2/2 fresh directories with [months16.py](cases/filtered-sales/months16.py), Python 3, pexpect and the released 0.3.1 wheel at `acc14436c7841b54be57c6c4e8afca6860dace9e`. All four outputs passed diff.

**Checking the selection before a bulk change** — Using the same selection in step 2, type 120 and press Ctrl+Enter in a terminal that sends that chord. The subtotal is 240 with or without Alt+; before typing. Only the visible-only selection keeps South at 200. Delete gives zero in both cases and clears South too with the ordinary selection. That selection does include three cells. The subtotal alone cannot confirm which ones changed. [bulk16.py](cases/filtered-sales/bulk16.py) repeats both checks on copies of visible.xlsx using pexpect and the Kitty keyboard sequence for Ctrl+Enter. Both checks agreed in 2/2 fresh folders, with eight diff passes.
